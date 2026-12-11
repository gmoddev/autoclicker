use crate::{native, Gate, NotifyInput};
use std::sync::{
    atomic::{AtomicU64, AtomicU8, Ordering},
    Arc, Mutex, OnceLock,
};
use windows_sys::Win32::{Foundation::*, System::Threading::*, UI::WindowsAndMessaging::*};

const LOCKED: u8 = 1;
const SLEEPING: u8 = 2;
const DISCONNECTED: u8 = 4;
#[derive(Clone, Copy, Debug)]
pub enum Event {
    Lock,
    Unlock,
    Sleep,
    Wake,
    Disconnect,
    Connect,
    FocusLost,
}
pub fn StateAfter(State: u8, Event: Event) -> u8 {
    match Event {
        Event::Lock => State | LOCKED,
        Event::Unlock => State & !LOCKED,
        Event::Sleep => State | SLEEPING,
        Event::Wake => State & !SLEEPING,
        Event::Disconnect => State | DISCONNECTED,
        Event::Connect => State & !DISCONNECTED,
        Event::FocusLost => State,
    }
}
pub struct Target {
    pub Pid: u32,
    Handle: isize,
    pub Exe: String,
    pub Label: String,
}
impl Drop for Target {
    fn drop(&mut self) {
        unsafe {
            native::CloseHandle(self.Handle);
        }
    }
}
pub struct Monitor {
    Gate: Arc<Gate>,
    State: AtomicU8,
    Revision: AtomicU64,
    Reason: AtomicU8,
    Target: Mutex<Option<Arc<Target>>>,
}
static MONITOR: OnceLock<Monitor> = OnceLock::new();
pub fn Initialize(Gate: Arc<Gate>) {
    let _ = MONITOR.set(Monitor {
        Gate,
        State: AtomicU8::new(0),
        Revision: AtomicU64::new(0),
        Reason: AtomicU8::new(0),
        Target: Mutex::new(None),
    });
}
pub fn Signal(Event: Event) {
    if let Some(M) = MONITOR.get() {
        SignalMonitor(M, Event);
    }
}
fn SignalMonitor(M: &Monitor, Event: Event) {
    let _ = M
        .State
        .fetch_update(Ordering::AcqRel, Ordering::Acquire, |S| {
            Some(StateAfter(S, Event))
        });
    M.Gate.Cancel();
    M.Target.lock().unwrap_or_else(|P| P.into_inner()).take();
    M.Reason.store(
        match Event {
            Event::Lock => 1,
            Event::Sleep => 2,
            Event::Disconnect => 3,
            Event::FocusLost => 4,
            _ => 5,
        },
        Ordering::Release,
    );
    M.Revision.fetch_add(1, Ordering::AcqRel);
    NotifyInput();
}
pub fn Revision() -> u64 {
    MONITOR
        .get()
        .map_or(0, |M| M.Revision.load(Ordering::Acquire))
}
pub fn Blocked() -> bool {
    MONITOR
        .get()
        .is_some_and(|M| M.State.load(Ordering::Acquire) != 0)
}
pub fn Message() -> &'static str {
    match MONITOR
        .get()
        .map_or(0, |M| M.Reason.load(Ordering::Acquire))
    {
        1 => "Windows locked. The session stopped.",
        2 => "Windows is going to sleep. The session stopped.",
        3 => "The Windows session disconnected. The session stopped.",
        4 => "The selected application lost focus. The session stopped.",
        _ => "Windows resumed. Release your hotkey, then activate it again.",
    }
}
pub fn ClearTarget() {
    if let Some(M) = MONITOR.get() {
        M.Target.lock().unwrap_or_else(|P| P.into_inner()).take();
    }
}
pub fn SetTarget(Target: Option<Arc<Target>>) {
    if let Some(M) = MONITOR.get() {
        *M.Target.lock().unwrap_or_else(|P| P.into_inner()) = Target;
    }
}
pub fn ForegroundChanged(Pid: u32) {
    if let Some(M) = MONITOR.get() {
        let Changed = M
            .Target
            .lock()
            .unwrap_or_else(|P| P.into_inner())
            .as_ref()
            .is_some_and(|T| T.Pid != Pid);
        if Changed {
            Signal(Event::FocusLost);
        }
    }
}
pub fn CanClick() -> bool {
    if Blocked() {
        return false;
    }
    if let Some(M) = MONITOR.get() {
        let Target = M.Target.lock().unwrap_or_else(|P| P.into_inner()).clone();
        if let Some(T) = Target {
            unsafe {
                let mut Pid = 0;
                GetWindowThreadProcessId(GetForegroundWindow(), &mut Pid);
                if Pid != T.Pid || WaitForSingleObject(T.Handle as HANDLE, 0) != WAIT_TIMEOUT {
                    Signal(Event::FocusLost);
                    return false;
                }
            }
        }
    }
    true
}
unsafe fn TargetFor(Window: HWND) -> Option<Target> {
    let mut Pid = 0;
    GetWindowThreadProcessId(Window, &mut Pid);
    if Pid == 0 || Pid == GetCurrentProcessId() {
        return None;
    }
    let Handle = OpenProcess(
        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
        0,
        Pid,
    );
    if Handle.is_null() {
        return None;
    }
    let mut Path = vec![0u16; 32768];
    let mut Length = Path.len() as u32;
    if QueryFullProcessImageNameW(Handle, 0, Path.as_mut_ptr(), &mut Length) == 0 {
        CloseHandle(Handle);
        return None;
    }
    let mut Text = [0u16; 512];
    let Count = GetWindowTextW(Window, Text.as_mut_ptr(), Text.len() as i32);
    Some(Target {
        Pid,
        Handle: Handle as isize,
        Exe: String::from_utf16_lossy(&Path[..Length as usize]),
        Label: String::from_utf16_lossy(&Text[..Count.max(0) as usize]).replace('\u{2014}', "-"),
    })
}
pub fn MatchForeground(Exe: &str) -> Result<Arc<Target>, String> {
    unsafe {
        let Target = TargetFor(GetForegroundWindow())
            .ok_or("Switch to the selected application and use your hotkey.")?;
        if !Target.Exe.eq_ignore_ascii_case(Exe) {
            return Err("Switch to the selected application and use your hotkey.".into());
        }
        Ok(Arc::new(Target))
    }
}
pub fn Applications() -> Vec<(String, String)> {
    unsafe {
        unsafe extern "system" fn Visit(Window: HWND, Param: isize) -> i32 {
            if IsWindowVisible(Window) != 0 && GetWindowTextLengthW(Window) > 0 {
                if let Some(Target) = TargetFor(Window) {
                    let List = &mut *(Param as *mut Vec<(String, String)>);
                    if !List
                        .iter()
                        .any(|(_, P)| P.eq_ignore_ascii_case(&Target.Exe))
                    {
                        let File = std::path::Path::new(&Target.Exe)
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy();
                        List.push((format!("{} ({File})", Target.Label), Target.Exe.clone()));
                    }
                }
            }
            1
        }
        let mut List: Vec<(String, String)> = Vec::new();
        EnumWindows(Some(Visit), &mut List as *mut _ as isize);
        List.sort_by(|A, B| A.0.cmp(&B.0));
        List
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn StopNotificationsCancelOldJobsAndResumeCannotRearmThem() {
        for (Stop, Resume) in [
            (Event::Lock, Event::Unlock),
            (Event::Sleep, Event::Wake),
            (Event::Disconnect, Event::Connect),
            (Event::FocusLost, Event::Connect),
        ] {
            let Gate = Arc::new(Gate::New(0));
            let M = Monitor {
                Gate: Gate.clone(),
                State: AtomicU8::new(0),
                Revision: AtomicU64::new(0),
                Reason: AtomicU8::new(0),
                Target: Mutex::new(None),
            };
            Gate.Arm(0).unwrap();
            SignalMonitor(&M, Stop);
            assert!(!Gate.Current(0));
            assert_eq!(unsafe { native::WaitForSingleObject(Gate.Event, 0) }, 0);
            SignalMonitor(&M, Resume);
            assert_eq!(M.State.load(Ordering::Acquire), 0);
            assert!(
                !Gate.Arm(0).unwrap(),
                "A resume notification cannot restart the old job"
            );
            assert_eq!(M.Revision.load(Ordering::Acquire), 2);
        }
    }
    #[test]
    fn WakeDoesNotUnlockALockedSession() {
        let S = StateAfter(StateAfter(0, Event::Lock), Event::Sleep);
        assert_ne!(StateAfter(S, Event::Wake), 0);
        assert_eq!(StateAfter(StateAfter(S, Event::Wake), Event::Unlock), 0);
    }
    #[test]
    fn ConnectDoesNotClearOtherStopConditions() {
        let S = StateAfter(StateAfter(0, Event::Disconnect), Event::Lock);
        assert_ne!(StateAfter(S, Event::Connect), 0);
        assert_eq!(StateAfter(StateAfter(S, Event::Connect), Event::Unlock), 0);
    }
}

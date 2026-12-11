use crate::safety;
use crate::{native, InputEvent, EMERGENCY};
use windows_sys::Win32::{System::RemoteDesktop::*, UI::Accessibility::*};
fn SessionEvent(Message: u32, W: usize) -> Option<safety::Event> {
    match (Message, W) {
        (0x2b1, 7) => Some(safety::Event::Lock),
        (0x2b1, 8) => Some(safety::Event::Unlock),
        (0x2b1, 2 | 4 | 6) => Some(safety::Event::Disconnect),
        (0x2b1, 1 | 3 | 5) => Some(safety::Event::Connect),
        (0x218, 4) => Some(safety::Event::Sleep),
        (0x218, 7 | 18) => Some(safety::Event::Wake),
        _ => None,
    }
}
unsafe extern "system" fn ForegroundEvent(
    _Hook: HWINEVENTHOOK,
    _Event: u32,
    Window: HWND,
    _Object: i32,
    _Child: i32,
    _Thread: u32,
    _Time: u32,
) {
    let mut Pid = 0;
    GetWindowThreadProcessId(Window, &mut Pid);
    safety::ForegroundChanged(Pid);
}
use std::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::mpsc,
    thread,
};
use windows_sys::Win32::{
    Foundation::HWND,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::*, WindowsAndMessaging::*},
};

pub struct HookWorker {
    ThreadId: u32,
    Worker: Option<thread::JoinHandle<()>>,
}

fn MouseTransitions(Flags: u16) -> impl Iterator<Item = (u32, bool)> {
    [
        (1, 1, true),
        (2, 1, false),
        (4, 2, true),
        (8, 2, false),
        (16, 4, true),
        (32, 4, false),
        (64, 5, true),
        (128, 5, false),
        (256, 6, true),
        (512, 6, false),
    ]
    .into_iter()
    .filter(move |(Flag, _, _)| Flags & Flag != 0)
    .map(|(_, Key, Down)| (Key, Down))
}
fn KeyboardKey(Key: u16, Scan: u16, Flags: u16) -> u32 {
    match Key {
        16 => unsafe { native::MapVirtualKeyW(Scan as u32, 3) },
        17 => {
            if Flags & 2 != 0 {
                163
            } else {
                162
            }
        }
        18 => {
            if Flags & 2 != 0 {
                165
            } else {
                164
            }
        }
        _ => Key as u32,
    }
}
unsafe fn ReadInput(Data: isize) {
    let mut Packet: RAWINPUT = zeroed();
    let mut Size = size_of::<RAWINPUT>() as u32;
    if GetRawInputData(
        Data as _,
        RID_INPUT,
        &mut Packet as *mut _ as _,
        &mut Size,
        size_of::<RAWINPUTHEADER>() as u32,
    ) == u32::MAX
    {
        return;
    }
    if Packet.header.hDevice.is_null() {
        return;
    }
    match Packet.header.dwType {
        0 => {
            let Mouse = Packet.data.mouse;
            if Mouse.ulExtraInformation == native::INPUT_TAG as u32 {
                return;
            }
            let Flags = Mouse.Anonymous.Anonymous.usButtonFlags;
            if Flags & 0x3ff == 0 {
                return;
            }
            let mut Point = zeroed();
            GetCursorPos(&mut Point);
            for (Key, Down) in MouseTransitions(Flags) {
                InputEvent(
                    Key,
                    Down,
                    native::POINT {
                        X: Point.x,
                        Y: Point.y,
                    },
                );
            }
        }
        1 => {
            let Key = Packet.data.keyboard;
            if Key.VKey == 255 || Key.ExtraInformation == native::INPUT_TAG as u32 {
                return;
            }
            let Virtual = KeyboardKey(Key.VKey, Key.MakeCode, Key.Flags);
            let Down = Key.Flags & 1 == 0;
            if Virtual == 123 && Down {
                if let Some(Gate) = EMERGENCY.get() {
                    Gate.Cancel();
                }
            }
            if (1..255).contains(&Virtual) {
                InputEvent(Virtual, Down, native::POINT::default());
            }
        }
        _ => {}
    }
}
unsafe extern "system" fn InputProc(Window: HWND, Message: u32, W: usize, L: isize) -> isize {
    if let Some(Event) = SessionEvent(Message, W) {
        safety::Signal(Event);
        return 1;
    }
    match Message {
        WM_INPUT => {
            ReadInput(L);
            DefWindowProcW(Window, Message, W, L)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(Window, Message, W, L),
    }
}
impl HookWorker {
    pub fn Start() -> Result<Self, String> {
        let (Ready, Receive) = mpsc::sync_channel(1);
        let Worker = thread::Builder::new()
            .name("PulseClickInput".into())
            .spawn(move || unsafe {
                let Instance = GetModuleHandleW(null());
                let Class = native::Wide("PulseClickInputSink");
                let Definition = WNDCLASSW {
                    lpfnWndProc: Some(InputProc),
                    hInstance: Instance,
                    lpszClassName: Class.as_ptr(),
                    ..zeroed()
                };
                if RegisterClassW(&Definition) == 0 {
                    let _ = Ready.send(Err("The input window could not be registered.".into()));
                    return;
                }
                let Window = CreateWindowExW(
                    WS_EX_TOOLWINDOW,
                    Class.as_ptr(),
                    native::Wide("PulseClick input").as_ptr(),
                    WS_OVERLAPPED,
                    0,
                    0,
                    0,
                    0,
                    null_mut(),
                    null_mut(),
                    Instance,
                    null(),
                );
                if Window.is_null() {
                    let _ = Ready.send(Err("The input window could not be created.".into()));
                    return;
                }
                let Devices = [
                    RAWINPUTDEVICE {
                        usUsagePage: 1,
                        usUsage: 2,
                        dwFlags: RIDEV_INPUTSINK,
                        hwndTarget: Window,
                    },
                    RAWINPUTDEVICE {
                        usUsagePage: 1,
                        usUsage: 6,
                        dwFlags: RIDEV_INPUTSINK,
                        hwndTarget: Window,
                    },
                ];
                if RegisterRawInputDevices(Devices.as_ptr(), 2, size_of::<RAWINPUTDEVICE>() as u32)
                    == 0
                {
                    let _ = Ready.send(Err(
                        "Keyboard and mouse input monitoring is unavailable.".into()
                    ));
                    DestroyWindow(Window);
                    return;
                }
                let Foreground = SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, null_mut(), Some(ForegroundEvent), 0, 0, WINEVENT_OUTOFCONTEXT);
                if WTSRegisterSessionNotification(Window, NOTIFY_FOR_THIS_SESSION) == 0 || Foreground.is_null() {
                    if !Foreground.is_null() { UnhookWinEvent(Foreground); }
                    WTSUnRegisterSessionNotification(Window);
                    let Remove=Devices.map(|D|RAWINPUTDEVICE{dwFlags:RIDEV_REMOVE,hwndTarget:null_mut(),..D});
                    RegisterRawInputDevices(Remove.as_ptr(),2,size_of::<RAWINPUTDEVICE>() as u32);
                    let _ = Ready.send(Err("Windows session monitoring is unavailable. Restart PulseClick before clicking.".into()));
                    DestroyWindow(Window);
                    return;
                }
                if Ready.send(Ok(native::GetCurrentThreadId())).is_ok() {
                    let mut Message = zeroed();
                    while GetMessageW(&mut Message, null_mut(), 0, 0) > 0 {
                        TranslateMessage(&Message);
                        DispatchMessageW(&Message);
                    }
                }
                let Remove = [
                    RAWINPUTDEVICE {
                        usUsagePage: 1,
                        usUsage: 2,
                        dwFlags: RIDEV_REMOVE,
                        hwndTarget: null_mut(),
                    },
                    RAWINPUTDEVICE {
                        usUsagePage: 1,
                        usUsage: 6,
                        dwFlags: RIDEV_REMOVE,
                        hwndTarget: null_mut(),
                    },
                ];
                safety::Signal(safety::Event::Disconnect);
                RegisterRawInputDevices(Remove.as_ptr(), 2, size_of::<RAWINPUTDEVICE>() as u32);
                WTSUnRegisterSessionNotification(Window);
                UnhookWinEvent(Foreground);
                DestroyWindow(Window);
            })
            .map_err(|E| format!("The input thread could not start: {E}"))?;
        match Receive.recv() {
            Ok(Ok(ThreadId)) => Ok(Self {
                ThreadId,
                Worker: Some(Worker),
            }),
            Other => {
                let _ = Worker.join();
                Err(match Other {
                    Ok(Err(E)) => E,
                    _ => "The input thread stopped during startup.".into(),
                })
            }
        }
    }
}
impl Drop for HookWorker {
    fn drop(&mut self) {
        unsafe {
            native::PostThreadMessageW(self.ThreadId, WM_QUIT, 0, 0);
        }
        if let Some(Worker) = self.Worker.take() {
            let _ = Worker.join();
        }
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn NativeInputAndSessionMonitorStartsWithoutActivatingAWindow() {
        let Worker = HookWorker::Start().expect("Raw input, foreground and WTS registration");
        drop(Worker);
    }
    #[test]
    fn SessionMessagesUseTheSafetyMonitor() {
        assert!(matches!(SessionEvent(0x2b1, 7), Some(safety::Event::Lock)));
        assert!(matches!(SessionEvent(0x218, 4), Some(safety::Event::Sleep)));
        assert!(matches!(SessionEvent(0x218, 18), Some(safety::Event::Wake)));
        assert!(SessionEvent(0x100, 123).is_none());
    }
    #[test]
    fn RawMouseButtonsMapWithoutMovement() {
        assert_eq!(MouseTransitions(0).count(), 0);
        assert_eq!(
            MouseTransitions(0x100 | 0x200).collect::<Vec<_>>(),
            vec![(6, true), (6, false)]
        );
        assert_eq!(
            MouseTransitions(1 | 8 | 16).collect::<Vec<_>>(),
            vec![(1, true), (2, false), (4, true)]
        );
    }
    #[test]
    fn RawKeyboardPreservesModifiers() {
        assert_eq!(KeyboardKey(17, 0, 0), 162);
        assert_eq!(KeyboardKey(17, 0, 2), 163);
        assert_eq!(KeyboardKey(18, 0, 2), 165);
        assert_eq!(KeyboardKey(16, 0x36, 0), 161);
    }
}

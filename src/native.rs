#![allow(non_snake_case, dead_code)]
use std::ffi::c_void;
pub type HWND = isize;
pub const INPUT_TAG: usize = 0x50554c53;
pub fn Wide(Text: &str) -> Vec<u16> {
    Text.encode_utf16().chain(Some(0)).collect()
}
#[repr(C)]
#[derive(Default, Clone, Copy, Debug)]
pub struct POINT {
    pub X: i32,
    pub Y: i32,
}
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct RECT {
    pub Left: i32,
    pub Top: i32,
    pub Right: i32,
    pub Bottom: i32,
}
#[repr(C)]
pub struct DRAWITEMSTRUCT {
    pub Kind: u32,
    pub Id: u32,
    pub ItemId: u32,
    pub Action: u32,
    pub State: u32,
    pub Window: HWND,
    pub Dc: isize,
    pub Rect: RECT,
    pub Data: usize,
}
#[repr(C)]
pub struct MEASUREITEMSTRUCT {
    pub Kind: u32,
    pub Id: u32,
    pub ItemId: u32,
    pub Width: u32,
    pub Height: u32,
    pub Data: usize,
}
#[repr(C)]
pub struct NMHDR {
    pub Window: HWND,
    pub Id: usize,
    pub Code: u32,
}
#[repr(C)]
pub struct NMCUSTOMDRAW {
    pub Header: NMHDR,
    pub Stage: u32,
    pub Dc: isize,
    pub Rect: RECT,
    pub Item: usize,
    pub State: u32,
    pub Param: isize,
}
#[repr(C)]
#[derive(Default)]
pub struct MSG {
    pub Window: HWND,
    pub Message: u32,
    pub W: usize,
    pub L: isize,
    pub Time: u32,
    pub Pt: POINT,
    pub Private: u32,
}
#[repr(C)]
pub struct WNDCLASSW {
    pub Style: u32,
    pub Proc: Option<unsafe extern "system" fn(HWND, u32, usize, isize) -> isize>,
    pub ClsExtra: i32,
    pub WndExtra: i32,
    pub Instance: isize,
    pub Icon: isize,
    pub Cursor: isize,
    pub Background: isize,
    pub Menu: *const u16,
    pub ClassName: *const u16,
}
#[repr(C)]
pub struct KBDLLHOOKSTRUCT {
    pub VkCode: u32,
    pub ScanCode: u32,
    pub Flags: u32,
    pub Time: u32,
    pub Extra: usize,
}
#[repr(C)]
pub struct MSLLHOOKSTRUCT {
    pub Pt: POINT,
    pub MouseData: u32,
    pub Flags: u32,
    pub Time: u32,
    pub Extra: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct MOUSEINPUT {
    Dx: i32,
    Dy: i32,
    Data: u32,
    Flags: u32,
    Time: u32,
    Extra: usize,
}
#[repr(C)]
#[derive(Clone, Copy)]
union INPUTDATA {
    Mouse: MOUSEINPUT,
    Padding: [u64; 4],
}
#[repr(C)]
#[derive(Clone, Copy)]
struct INPUT {
    Kind: u32,
    Data: INPUTDATA,
}
#[link(name = "user32")]
extern "system" {
    pub fn RegisterClassW(Class: *const WNDCLASSW) -> u16;
    pub fn CreateWindowExW(
        Ex: u32,
        Class: *const u16,
        Text: *const u16,
        Style: u32,
        X: i32,
        Y: i32,
        W: i32,
        H: i32,
        Parent: HWND,
        Menu: isize,
        Instance: isize,
        Param: *const c_void,
    ) -> HWND;
    pub fn DefWindowProcW(Window: HWND, Message: u32, W: usize, L: isize) -> isize;
    pub fn DestroyWindow(Window: HWND) -> i32;
    pub fn ShowWindow(Window: HWND, Cmd: i32) -> i32;
    pub fn MoveWindow(Window: HWND, X: i32, Y: i32, W: i32, H: i32, Repaint: i32) -> i32;
    pub fn SetWindowPos(
        Window: HWND,
        After: HWND,
        X: i32,
        Y: i32,
        W: i32,
        H: i32,
        Flags: u32,
    ) -> i32;
    pub fn InvalidateRect(Window: HWND, Rect: *const RECT, Erase: i32) -> i32;
    pub fn GetFocus() -> HWND;
    pub fn SetFocus(Window: HWND) -> HWND;
    pub fn GetWindowLongW(Window: HWND, Index: i32) -> i32;
    pub fn GetDlgCtrlID(Window: HWND) -> i32;
    pub fn GetClassNameW(Window: HWND, Name: *mut u16, Max: i32) -> i32;
    pub fn IsWindowEnabled(Window: HWND) -> i32;
    pub fn GetDC(Window: HWND) -> isize;
    pub fn ReleaseDC(Window: HWND, Dc: isize) -> i32;
    pub fn DrawTextW(Dc: isize, Text: *const u16, Count: i32, Rect: *mut RECT, Flags: u32) -> i32;
    pub fn FrameRect(Dc: isize, Rect: *const RECT, Brush: isize) -> i32;
    pub fn DrawFocusRect(Dc: isize, Rect: *const RECT) -> i32;
    pub fn PostQuitMessage(Code: i32);
    pub fn GetMessageW(Message: *mut MSG, Window: HWND, Min: u32, Max: u32) -> i32;
    pub fn PeekMessageW(Message: *mut MSG, Window: HWND, Min: u32, Max: u32, Remove: u32) -> i32;
    pub fn PostThreadMessageW(Thread: u32, Message: u32, W: usize, L: isize) -> i32;
    pub fn PostMessageW(Window: HWND, Message: u32, W: usize, L: isize) -> i32;
    pub fn IsWindowVisible(Window: HWND) -> i32;
    pub fn TranslateMessage(Message: *const MSG) -> i32;
    pub fn DispatchMessageW(Message: *const MSG) -> isize;
    pub fn IsDialogMessageW(Window: HWND, Message: *const MSG) -> i32;
    pub fn GetDlgItem(Window: HWND, Id: i32) -> HWND;
    pub fn EnableWindow(Window: HWND, Enable: i32) -> i32;
    pub fn SendMessageW(Window: HWND, Message: u32, W: usize, L: isize) -> isize;
    pub fn SetWindowTextW(Window: HWND, Text: *const u16) -> i32;
    pub fn GetWindowTextW(Window: HWND, Text: *mut u16, Max: i32) -> i32;
    pub fn GetWindowTextLengthW(Window: HWND) -> i32;
    pub fn SetTimer(Window: HWND, Id: usize, Ms: u32, Callback: *const c_void) -> usize;
    pub fn KillTimer(Window: HWND, Id: usize) -> i32;
    pub fn SetWindowsHookExW(
        Id: i32,
        Hook: Option<unsafe extern "system" fn(i32, usize, isize) -> isize>,
        Instance: isize,
        Thread: u32,
    ) -> isize;
    pub fn CallNextHookEx(Hook: isize, Code: i32, W: usize, L: isize) -> isize;
    pub fn UnhookWindowsHookEx(Hook: isize) -> i32;
    pub fn MapVirtualKeyW(Code: u32, Kind: u32) -> u32;
    pub fn GetKeyNameTextW(Param: i32, Text: *mut u16, Max: i32) -> i32;
    pub fn GetAsyncKeyState(Key: i32) -> i16;
    pub fn SetProcessDPIAware() -> i32;
    pub fn LoadCursorW(Instance: isize, Name: *const u16) -> isize;
    pub fn LoadIconW(Instance: isize, Name: *const u16) -> isize;
    pub fn GetSysColorBrush(Index: i32) -> isize;
    pub fn GetClientRect(Window: HWND, Rect: *mut RECT) -> i32;
    pub fn GetWindowRect(Window: HWND, Rect: *mut RECT) -> i32;
    pub fn ClientToScreen(Window: HWND, Point: *mut POINT) -> i32;
    pub fn FillRect(Dc: isize, Rect: *const RECT, Brush: isize) -> i32;
    pub fn WindowFromPoint(Point: POINT) -> HWND;
    pub fn GetAncestor(Window: HWND, Flags: u32) -> HWND;
    fn SendInput(Count: u32, Inputs: *const INPUT, Size: i32) -> u32;
    pub fn GetSystemMetrics(Index: i32) -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    pub fn GetModuleHandleW(Name: *const u16) -> isize;
    pub fn GetSystemDirectoryW(Buffer: *mut u16, Size: u32) -> u32;
    pub fn MoveFileExW(Old: *const u16, New: *const u16, Flags: u32) -> i32;
    pub fn SetErrorMode(Mode: u32) -> u32;
    pub fn CreateMutexW(Attributes: *const c_void, Owner: i32, Name: *const u16) -> isize;
    pub fn GetLastError() -> u32;
    pub fn GetCurrentThreadId() -> u32;
    pub fn CloseHandle(Handle: isize) -> i32;
    pub fn CreateWaitableTimerExW(
        Attributes: *const c_void,
        Name: *const u16,
        Flags: u32,
        Access: u32,
    ) -> isize;
    pub fn SetWaitableTimerEx(
        Timer: isize,
        Due: *const i64,
        Period: i32,
        Completion: *const c_void,
        Arg: *const c_void,
        Wake: *const c_void,
        Tolerance: u32,
    ) -> i32;
    pub fn WaitForSingleObject(Handle: isize, Milliseconds: u32) -> u32;
    pub fn CreateEventW(
        Attributes: *const c_void,
        Manual: i32,
        Initial: i32,
        Name: *const u16,
    ) -> isize;
    pub fn SetEvent(Event: isize) -> i32;
    pub fn ResetEvent(Event: isize) -> i32;
    pub fn WaitForMultipleObjects(
        Count: u32,
        Handles: *const isize,
        All: i32,
        Milliseconds: u32,
    ) -> u32;
}
#[link(name = "gdi32")]
extern "system" {
    pub fn CreateFontW(
        H: i32,
        W: i32,
        E: i32,
        O: i32,
        Weight: i32,
        Italic: u32,
        Underline: u32,
        Strike: u32,
        Charset: u32,
        Output: u32,
        Clip: u32,
        Quality: u32,
        Pitch: u32,
        Face: *const u16,
    ) -> isize;
    pub fn CreateSolidBrush(Color: u32) -> isize;
    pub fn DeleteObject(Object: isize) -> i32;
    pub fn SetBkMode(Dc: isize, Mode: i32) -> i32;
    pub fn SetTextColor(Dc: isize, Color: u32) -> u32;
    pub fn SetBkColor(Dc: isize, Color: u32) -> u32;
    pub fn SelectObject(Dc: isize, Object: isize) -> isize;
    pub fn SetViewportOrgEx(Dc: isize, X: i32, Y: i32, Old: *mut POINT) -> i32;
}
#[link(name = "uxtheme")]
extern "system" {
    pub fn SetWindowTheme(Window: HWND, Class: *const u16, Id: *const u16) -> i32;
}
#[link(name = "comctl32")]
extern "system" {
    pub fn SetWindowSubclass(
        Window: HWND,
        Proc: Option<unsafe extern "system" fn(HWND, u32, usize, isize, usize, usize) -> isize>,
        Id: usize,
        Data: usize,
    ) -> i32;
    pub fn DefSubclassProc(Window: HWND, Message: u32, W: usize, L: isize) -> isize;
}
#[link(name = "dwmapi")]
extern "system" {
    pub fn DwmSetWindowAttribute(Window: HWND, Attribute: u32, Value: *const i32, Size: u32)
        -> i32;
}
unsafe fn ClickInputs(Button: usize, Position: Option<(i32, i32)>) -> Result<Vec<INPUT>, String> {
    let (Down, Up, Data) = match Button {
        0 => (2, 4, 0),
        1 => (8, 16, 0),
        2 => (32, 64, 0),
        3 => (128, 256, 1),
        4 => (128, 256, 2),
        _ => return Err("Invalid mouse button.".into()),
    };
    let mut Inputs = Vec::with_capacity(3);
    if let Some((X, Y)) = Position {
        let Left = GetSystemMetrics(76);
        let Top = GetSystemMetrics(77);
        let W = GetSystemMetrics(78);
        let H = GetSystemMetrics(79);
        if W <= 1
            || H <= 1
            || X < Left
            || Y < Top
            || X as i64 >= Left as i64 + W as i64
            || Y as i64 >= Top as i64 + H as i64
        {
            return Err("Target position is outside the connected displays.".into());
        }
        Inputs.push(INPUT {
            Kind: 0,
            Data: INPUTDATA {
                Mouse: MOUSEINPUT {
                    Dx: (((X - Left) as i64 * 65535) / (W - 1) as i64) as i32,
                    Dy: (((Y - Top) as i64 * 65535) / (H - 1) as i64) as i32,
                    Data: 0,
                    Flags: 0xc001,
                    Time: 0,
                    Extra: INPUT_TAG,
                },
            },
        });
    }
    for Flags in [Down, Up] {
        Inputs.push(INPUT {
            Kind: 0,
            Data: INPUTDATA {
                Mouse: MOUSEINPUT {
                    Dx: 0,
                    Dy: 0,
                    Data,
                    Flags,
                    Time: 0,
                    Extra: INPUT_TAG,
                },
            },
        });
    }
    Ok(Inputs)
}
pub unsafe fn SendClick(Button: usize, Position: Option<(i32, i32)>) -> Result<(), String> {
    let Inputs = ClickInputs(Button, Position)?;
    let Sent = SendInput(
        Inputs.len() as u32,
        Inputs.as_ptr(),
        std::mem::size_of::<INPUT>() as i32,
    );
    if Sent != Inputs.len() as u32 {
        // Best effort release if Windows accepted only part of the pair.
        let Release = Inputs[Inputs.len() - 1];
        SendInput(1, &Release, std::mem::size_of::<INPUT>() as i32);
        return Err(
            "Windows blocked click input. The target may be elevated above PulseClick.".into(),
        );
    }
    Ok(())
}
pub fn WithRelease<S: FnMut(bool) -> Result<(), String>, W: FnOnce()>(
    mut Send: S,
    Wait: W,
) -> Result<(), String> {
    struct Guard<'a, S: FnMut(bool) -> Result<(), String>>(&'a mut S, bool);
    impl<S: FnMut(bool) -> Result<(), String>> Drop for Guard<'_, S> {
        fn drop(&mut self) {
            if self.1 {
                let _ = (self.0)(false);
            }
        }
    }
    let mut ReleaseGuard = Guard(&mut Send, true);
    (ReleaseGuard.0)(true)?;
    Wait();
    let Result = (ReleaseGuard.0)(false);
    if Result.is_ok() {
        ReleaseGuard.1 = false;
    }
    Result
}
pub unsafe fn SendHeldClick(
    Button: usize,
    Position: Option<(i32, i32)>,
    Hold: std::time::Duration,
    Gate: &crate::Gate,
    Epoch: u64,
) -> Result<(), String> {
    if Hold.is_zero() {
        return SendClick(Button, Position);
    }
    let Inputs = ClickInputs(Button, Position)?;
    WithRelease(
        |Down| {
            let Slice = if Down {
                &Inputs[..Inputs.len() - 1]
            } else {
                &Inputs[Inputs.len() - 1..]
            };
            if SendInput(
                Slice.len() as u32,
                Slice.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            ) == Slice.len() as u32
            {
                Ok(())
            } else {
                Err("Windows blocked mouse input. Clicking stopped.".into())
            }
        },
        || {
            Gate.Wait(Epoch, Hold);
        },
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn HeldInputAlwaysReleasesOnCancellationAndPanic() {
        let mut Events = vec![];
        WithRelease(
            |D| {
                Events.push(D);
                Ok(())
            },
            || {},
        )
        .unwrap();
        assert_eq!(Events, vec![true, false]);
        Events.clear();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _ = WithRelease(
                |D| {
                    Events.push(D);
                    Ok(())
                },
                || panic!("mock cancellation"),
            );
        }));
        assert_eq!(Events, vec![true, false]);
    }
    #[test]
    fn FailedDownReleasesAndFailedUpRetries() {
        for FailDown in [true, false] {
            let mut Events = vec![];
            let mut Failed = false;
            assert!(WithRelease(
                |Down| {
                    Events.push(Down);
                    if !Failed && Down == FailDown {
                        Failed = true;
                        Err("Mock input failure".into())
                    } else {
                        Ok(())
                    }
                },
                || {}
            )
            .is_err());
            assert_eq!(
                Events,
                if FailDown {
                    vec![true, false]
                } else {
                    vec![true, false, false]
                }
            );
        }
    }
    #[test]
    fn CancelledHoldReleasesWithoutWaitingForItsDeadline() {
        let Gate = std::sync::Arc::new(crate::Gate::New(0));
        let Other = Gate.clone();
        let Worker = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(15));
            Other.Cancel();
        });
        let Started = std::time::Instant::now();
        let mut Events = vec![];
        WithRelease(
            |Down| {
                Events.push(Down);
                Ok(())
            },
            || {
                assert!(!Gate.Wait(0, std::time::Duration::from_secs(60)));
            },
        )
        .unwrap();
        Worker.join().unwrap();
        assert_eq!(Events, vec![true, false]);
        assert!(Started.elapsed() < std::time::Duration::from_secs(1));
    }
    #[test]
    fn FollowCursorNeverInjectsMovement() {
        unsafe {
            for (Button, Down, Up, Data) in [
                (0, 2, 4, 0),
                (1, 8, 16, 0),
                (2, 32, 64, 0),
                (3, 128, 256, 1),
                (4, 128, 256, 2),
            ] {
                let Inputs = ClickInputs(Button, None).unwrap();
                assert_eq!(Inputs.len(), 2);
                assert_eq!(std::mem::size_of::<INPUT>(), 40);
                for (Input, Expected) in Inputs.iter().zip([Down, Up]) {
                    assert_eq!(Input.Kind, 0);
                    let Mouse = Input.Data.Mouse;
                    assert_eq!(Mouse.Flags, Expected);
                    assert_eq!(Mouse.Flags & 0xc001, 0);
                    assert_eq!((Mouse.Dx, Mouse.Dy), (0, 0));
                    assert_eq!(Mouse.Data, Data);
                    assert_eq!(Mouse.Extra, INPUT_TAG);
                }
            }
        }
    }
}

//! Explicit, local-only capture inside the test pad. No global input recording.
use crate::{
    native::{Wide, INPUT_TAG},
    rhythm::{self, Options, Sample},
};
use std::{
    cell::{Cell, RefCell},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::Input::KeyboardAndMouse::{EnableWindow, GetCapture, ReleaseCapture, SetCapture},
};
use windows_sys::Win32::{System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};
static OPEN: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
static CLOSED: AtomicBool = AtomicBool::new(false);
pub fn JustClosed() -> bool {
    CLOSED.swap(false, Ordering::AcqRel)
}
static RESULT: Mutex<Option<(Options, bool)>> = Mutex::new(None);
pub fn IsOpen() -> bool {
    OPEN.load(Ordering::Acquire)
}
pub fn Stop() {
    STOP.store(true, Ordering::Release);
}
pub fn Take() -> Option<(Options, bool)> {
    RESULT.lock().ok()?.take()
}
struct State {
    Parent: isize,
    Options: Options,
    Started: Option<Instant>,
    Down: Option<Instant>,
    Last: Option<Instant>,
    Samples: Vec<Sample>,
    Validation: bool,
    Font: isize,
    Brush: windows_sys::Win32::Graphics::Gdi::HBRUSH,
}
impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            crate::native::DeleteObject(self.Font);
            DeleteObject(self.Brush as _);
        }
    }
}
struct WindowState {
    Data: RefCell<State>,
    Owned: Cell<bool>,
}
fn Measure(Last: Instant, Down: Instant, Up: Instant) -> Option<Sample> {
    let IntervalMs = Down.checked_duration_since(Last)?.as_secs_f64() * 1000.0;
    let HoldMs = Up.checked_duration_since(Down)?.as_secs_f64() * 1000.0;
    ((1.0..=100000.0).contains(&IntervalMs) && HoldMs <= 10000.0)
        .then_some(Sample { IntervalMs, HoldMs })
}
unsafe fn Text(W: windows_sys::Win32::Foundation::HWND, Id: i32, T: &str) {
    SetWindowTextW(GetDlgItem(W, Id), Wide(T).as_ptr());
}
unsafe fn Finish(W: windows_sys::Win32::Foundation::HWND, S: &mut State) {
    if GetCapture() == W {
        ReleaseCapture();
    }
    S.Started = None;
    S.Down = None;
    S.Last = None;
    if !S.Samples.is_empty() {
        if S.Validation {
            S.Options.Validation = S.Samples.clone();
        } else {
            S.Options.Training = S.Samples.clone();
        }
    }
    Text(
        W,
        90,
        &format!(
            "{}\r\n{}",
            if S.Validation {
                "Validation run saved in this window."
            } else {
                "Training run saved in this window."
            },
            rhythm::Summary(&S.Samples)
        ),
    );
}
unsafe extern "system" fn Proc(
    W: windows_sys::Win32::Foundation::HWND,
    M: u32,
    A: usize,
    B: isize,
) -> isize {
    if M == WM_NCCREATE {
        let C = &*(B as *const CREATESTRUCTW);
        SetWindowLongPtrW(W, GWLP_USERDATA, C.lpCreateParams as isize);
    }
    let P = GetWindowLongPtrW(W, GWLP_USERDATA) as *mut WindowState;
    if P.is_null() {
        return DefWindowProcW(W, M, A, B);
    }
    if M == WM_CLOSE {
        DestroyWindow(W);
        return 0;
    }
    if M == WM_NCDESTROY {
        SetWindowLongPtrW(W, GWLP_USERDATA, 0);
        if (*P).Owned.get() {
            drop(Box::from_raw(P));
        }
        return DefWindowProcW(W, M, A, B);
    }
    // Win32 can send nested messages during capture, painting and control creation.
    // Reentrant messages must not create overlapping mutable state references.
    let Ok(mut Borrow) = (*P).Data.try_borrow_mut() else {
        return DefWindowProcW(W, M, A, B);
    };
    let S = &mut *Borrow;
    match M {
        WM_CREATE => {
            let Make = |Class: &str, T: &str, Id: i32, X, Y, Width, Height, Style| {
                let Style = if Class == "BUTTON" {
                    (Style & !15) | BS_OWNERDRAW as u32
                } else {
                    Style
                };
                let H = CreateWindowExW(
                    0,
                    Wide(Class).as_ptr(),
                    Wide(T).as_ptr(),
                    WS_CHILD | WS_VISIBLE | Style,
                    X,
                    Y,
                    Width,
                    Height,
                    W,
                    Id as _,
                    GetModuleHandleW(std::ptr::null()),
                    std::ptr::null(),
                );
                SendMessageW(H, WM_SETFONT, S.Font as usize, 1);
                H
            };
            Make(
                "STATIC",
                "Clicking tester and rhythm settings",
                0,
                18,
                12,
                640,
                26,
                0,
            );
            Make("STATIC","Only left clicks inside the pad are measured. No positions or other-app input are saved.\r\nRecord separate training and validation runs. Each run lasts up to 30 seconds. F12 stops.",0,18,44,660,48,0);
            Make(
                "BUTTON",
                "Record training",
                1,
                18,
                98,
                160,
                32,
                BS_PUSHBUTTON as u32,
            );
            Make(
                "BUTTON",
                "Record validation",
                2,
                190,
                98,
                160,
                32,
                BS_PUSHBUTTON as u32,
            );
            Make(
                "BUTTON",
                "Finish run",
                3,
                362,
                98,
                140,
                32,
                BS_PUSHBUTTON as u32,
            );
            Make(
                "STATIC",
                "CLICK IN THE EMPTY PAD BELOW",
                0,
                18,
                143,
                650,
                24,
                0,
            );
            // Static controls without SS_NOTIFY return HTTRANSPARENT, so pad
            // mouse messages still reach this window while the border prints natively.
            Make(
                "STATIC", "", 91, 18, 175, 662, 165, 13, // SS_OWNERDRAW
            );
            Make(
                "STATIC",
                "No recording in progress.",
                90,
                18,
                350,
                660,
                72,
                0,
            );
            let Values = [
                S.Options.JitterPercent,
                S.Options.DriftPercent,
                S.Options.DriftTimescaleMs,
                S.Options.MotorVariationMs,
                S.Options.HoldMinMs,
                S.Options.HoldMaxMs,
                S.Options.SlowdownPercent,
                S.Options.SlowdownSeconds,
            ];
            for (I, Label) in [
                "Jitter % (0-50)",
                "Drift % (0-50)",
                "Drift timescale ms (50-60000)",
                "Motor variation ms (0-100)",
                "Hold minimum ms (0-200)",
                "Hold maximum ms (0-200)",
                "Session slowdown % (0-80)",
                "Slowdown duration seconds",
            ]
            .iter()
            .enumerate()
            {
                let X = 18 + (I % 2) as i32 * 340;
                let Y = 430 + (I / 2) as i32 * 55;
                Make("STATIC", Label, 0, X, Y, 310, 22, 0);
                Make(
                    "EDIT",
                    &Values[I].to_string(),
                    20 + I as i32,
                    X,
                    Y + 23,
                    300,
                    26,
                    WS_BORDER | ES_AUTOHSCROLL as u32,
                );
            }
            Make(
                "BUTTON",
                "Save settings",
                4,
                18,
                660,
                160,
                32,
                BS_PUSHBUTTON as u32,
            );
            Make(
                "BUTTON",
                "Use personal rhythm",
                5,
                190,
                660,
                190,
                32,
                BS_PUSHBUTTON as u32,
            );
            Make(
                "BUTTON",
                "Close",
                6,
                392,
                660,
                110,
                32,
                BS_PUSHBUTTON as u32,
            );
            Text(W,90,&format!("Training: {} intervals. Validation: {} intervals.\r\nStart a run to measure clicking. Slowdown 0% disables session slowdown.",S.Options.Training.len(),S.Options.Validation.len()));
            Make(
                "BUTTON",
                "Clear recordings",
                8,
                514,
                660,
                160,
                32,
                BS_PUSHBUTTON as u32,
            );
            Make(
                "BUTTON",
                "Compare runs",
                7,
                514,
                98,
                160,
                32,
                BS_PUSHBUTTON as u32,
            );
            SetTimer(W, 1, 100, None);
            0
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let X = (B & 65535) as i16 as i32;
            let Y = ((B >> 16) & 65535) as i16 as i32;
            if S.Started.is_some()
                && (18..680).contains(&X)
                && (175..340).contains(&Y)
                && S.Down.is_none()
                && GetMessageExtraInfo() as usize != INPUT_TAG
            {
                S.Down = Some(Instant::now());
                SetCapture(W);
            }
            0
        }
        WM_CAPTURECHANGED => {
            if S.Down.take().is_some() {
                S.Last = None;
            }
            0
        }
        WM_LBUTTONUP => {
            if GetMessageExtraInfo() as usize != INPUT_TAG {
                if let Some(Down) = S.Down.take() {
                    ReleaseCapture();
                    if let Some(Last) = S.Last {
                        if let Some(Sample) = Measure(Last, Down, Instant::now()) {
                            if S.Samples.len() < 10000 {
                                S.Samples.push(Sample);
                            }
                        }
                    }
                    S.Last = Some(Down);
                }
            }
            0
        }
        WM_COMMAND => {
            match A & 65535 {
                1 | 2 => {
                    STOP.store(false, Ordering::Release);
                    Finish(W, S);
                    S.Validation = A & 65535 == 2;
                    S.Started = Some(Instant::now());
                    S.Samples.clear();
                    S.Down = None;
                    S.Last = None;
                    Text(
                        W,
                        90,
                        "Recording. Click in the pad above at your comfortable pace.",
                    );
                }
                3 => Finish(W, S),
                7 => {
                    Finish(W, S);
                    Text(W, 90, &rhythm::Comparison(&S.Options));
                }
                8 => {
                    Finish(W, S);
                    S.Options.Training.clear();
                    S.Options.Validation.clear();
                    S.Samples.clear();
                    Text(
                        W,
                        90,
                        "Recordings cleared in this draft. Save settings to keep the change.",
                    );
                }
                6 => {
                    PostMessageW(W, WM_CLOSE, 0, 0);
                }
                4 | 5 => {
                    Finish(W, S);
                    let Read = |Id| -> Result<f64, String> {
                        let mut T = [0u16; 128];
                        let N = GetWindowTextW(GetDlgItem(W, Id), T.as_mut_ptr(), 128);
                        String::from_utf16_lossy(&T[..N.max(0) as usize])
                            .parse()
                            .map_err(|_| "Enter valid numbers for rhythm settings.".into())
                    };
                    let R = (|| -> Result<Options, String> {
                        let mut O = S.Options.clone();
                        O.JitterPercent = Read(20)?;
                        O.DriftPercent = Read(21)?;
                        O.DriftTimescaleMs = Read(22)?;
                        O.MotorVariationMs = Read(23)?;
                        O.HoldMinMs = Read(24)?;
                        O.HoldMaxMs = Read(25)?;
                        O.SlowdownPercent = Read(26)?;
                        O.SlowdownSeconds = Read(27)?;
                        O.Validate()?;
                        if A & 65535 == 5 && (O.Training.len() < 20 || O.Validation.len() < 20) {
                            return Err("Record separate training and validation runs of at least 20 intervals each.".into());
                        }
                        Ok(O)
                    })();
                    match R {
                        Ok(O) => {
                            if let Ok(mut Result) = RESULT.lock() {
                                *Result = Some((O, A & 65535 == 5));
                            }
                            PostMessageW(W, WM_CLOSE, 0, 0);
                        }
                        Err(E) => Text(W, 90, &E),
                    }
                }
                _ => {}
            }
            0
        }
        WM_TIMER => {
            if S.Started.is_some() {
                if STOP.swap(false, Ordering::AcqRel)
                    || crate::safety::Blocked()
                    || S.Started
                        .is_some_and(|T| T.elapsed() >= Duration::from_secs(30))
                {
                    Finish(W, S);
                } else {
                    Text(
                        W,
                        90,
                        &format!(
                            "Recording {:.1}/30 seconds\r\n{}",
                            S.Started.unwrap().elapsed().as_secs_f64(),
                            rhythm::Summary(&S.Samples)
                        ),
                    );
                }
            }
            0
        }
        WM_ACTIVATE if A & 65535 == 0 => {
            if S.Started.is_some() {
                Finish(W, S);
            }
            0
        }
        WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
            SetTextColor(A as _, crate::appearance::TEXT);
            SetBkColor(A as _, crate::appearance::BACKGROUND);
            S.Brush as isize
        }
        WM_DRAWITEM => {
            let Item = &*(B as *const crate::native::DRAWITEMSTRUCT);
            if Item.Id == 91 {
                let Border = crate::native::CreateSolidBrush(crate::appearance::BORDER);
                crate::native::FillRect(Item.Dc, &Item.Rect, S.Brush as _);
                crate::native::FrameRect(Item.Dc, &Item.Rect, Border);
                crate::native::DeleteObject(Border);
                return 1;
            }
            crate::appearance::DrawButton(
                Item.Window,
                Item.Dc,
                Item.Rect,
                Item.State,
                S.Font,
                false,
            );
            1
        }
        WM_ERASEBKGND => {
            let mut R = std::mem::zeroed();
            GetClientRect(W, &mut R);
            FillRect(A as _, &R, S.Brush);
            1
        }
        WM_DESTROY => {
            if GetCapture() == W {
                ReleaseCapture();
            }
            KillTimer(W, 1);
            EnableWindow(S.Parent as _, 1);
            OPEN.store(false, Ordering::Release);
            CLOSED.store(true, Ordering::Release);
            crate::NotifyInput();
            0
        }
        _ => DefWindowProcW(W, M, A, B),
    }
}
pub fn Open(Parent: isize, Options: Options) -> Result<(), String> {
    OpenWithVisibility(Parent, Options, true).map(|_| ())
}
pub fn OpenWithVisibility(
    Parent: isize,
    Options: Options,
    Visible: bool,
) -> Result<windows_sys::Win32::Foundation::HWND, String> {
    unsafe {
        if OPEN.swap(true, Ordering::AcqRel) {
            return Err("The clicking tester is already open.".into());
        }
        STOP.store(false, Ordering::Release);
        let Class = Wide("PulseClickTester");
        let C = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(Proc),
            hInstance: GetModuleHandleW(std::ptr::null()),
            hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_WINDOW),
            lpszClassName: Class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&C);
        let Font = crate::native::CreateFontW(
            -16,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            Wide("Segoe UI").as_ptr(),
        );
        let State = State {
            Parent,
            Options,
            Started: None,
            Down: None,
            Last: None,
            Samples: vec![],
            Validation: false,
            Font,
            Brush: CreateSolidBrush(crate::appearance::BACKGROUND),
        };
        let Owned = Box::new(WindowState {
            Data: RefCell::new(State),
            Owned: Cell::new(false),
        });
        let Pointer = &*Owned as *const WindowState;
        let W = CreateWindowExW(
            0,
            Class.as_ptr(),
            Wide("PulseClick clicking tester").as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            100,
            80,
            720,
            750,
            Parent as _,
            std::ptr::null_mut(),
            GetModuleHandleW(std::ptr::null()),
            Pointer as _,
        );
        if W.is_null() {
            OPEN.store(false, Ordering::Release);
            return Err("Could not open the clicking tester.".into());
        }
        Owned.Owned.set(true);
        let _ = Box::into_raw(Owned);
        EnableWindow(Parent as _, 0);
        let Dark = 1;
        crate::native::DwmSetWindowAttribute(W as _, 20, &Dark, 4);
        if Visible {
            ShowWindow(W, SW_SHOW);
        }
        Ok(W)
    }
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn MeasurementSeparatesDownIntervalsFromHoldTime() {
        let Last = Instant::now();
        let Down = Last + Duration::from_millis(83);
        let Up = Down + Duration::from_millis(17);
        assert_eq!(
            Measure(Last, Down, Up),
            Some(Sample {
                IntervalMs: 83.0,
                HoldMs: 17.0
            })
        );
        assert!(Measure(Down, Last, Up).is_none());
        assert!(Measure(Last, Last, Up).is_none());
        assert!(Measure(Last, Down, Down + Duration::from_secs(11)).is_none());
    }
    #[test]
    fn TesterHasSeparateRunsAndSavesOnlyOnRequest() {
        let _Guard = crate::UI_TEST_LOCK
            .lock()
            .unwrap_or_else(|P| P.into_inner());
        unsafe {
            let W = OpenWithVisibility(0, Options::default(), false).unwrap();
            assert_eq!(
                SendMessageW(GetDlgItem(W, 91), WM_NCHITTEST, 0, 0),
                HTTRANSPARENT as isize
            );
            crate::preview::Render(W as _, "TestResults/ClickingTester.bmp");
            let Pointer = GetWindowLongPtrW(W, GWLP_USERDATA) as *mut WindowState;
            assert!((*Pointer).Data.borrow().Started.is_none());
            assert!((*Pointer).Data.borrow().Options.Training.is_empty());
            SendMessageW(W, WM_COMMAND, 1, 0);
            assert!((*Pointer).Data.borrow().Started.is_some());
            Stop();
            SendMessageW(W, WM_TIMER, 1, 0);
            assert!((*Pointer).Data.borrow().Started.is_none());
            let mut Draft = (*Pointer).Data.borrow_mut();
            let S = &mut *Draft;
            S.Samples = vec![
                Sample {
                    IntervalMs: 100.0,
                    HoldMs: 20.0
                };
                25
            ];
            Finish(W, S);
            S.Validation = true;
            S.Samples = vec![
                Sample {
                    IntervalMs: 110.0,
                    HoldMs: 25.0
                };
                25
            ];
            Finish(W, S);
            assert_eq!(S.Options.Training[0].IntervalMs, 100.0);
            assert_eq!(S.Options.Validation[0].IntervalMs, 110.0);
            assert!(Take().is_none());
            assert!(rhythm::Comparison(&S.Options).contains("KS distance"));
            drop(Draft);
            SendMessageW(W, WM_COMMAND, 5, 0);
            let mut Message = std::mem::zeroed();
            assert_ne!(
                PeekMessageW(&mut Message, W, WM_CLOSE, WM_CLOSE, PM_REMOVE),
                0
            );
            DispatchMessageW(&Message);
            let (Saved, Personal) = Take().unwrap();
            assert!(Personal);
            assert_eq!(Saved.Training.len(), 25);
            assert!(!IsOpen());
            JustClosed();
            let DraftWindow = OpenWithVisibility(0, Saved.clone(), false).unwrap();
            SendMessageW(DraftWindow, WM_COMMAND, 8, 0);
            SendMessageW(DraftWindow, WM_COMMAND, 6, 0);
            assert_ne!(
                PeekMessageW(&mut Message, DraftWindow, WM_CLOSE, WM_CLOSE, PM_REMOVE),
                0
            );
            DispatchMessageW(&Message);
            assert!(Take().is_none());
            assert_eq!(Saved.Training.len(), 25);
            assert!(!IsOpen());
            JustClosed();
        }
    }
}

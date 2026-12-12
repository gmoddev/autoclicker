//! A small native installer/preferences window. It never displays error dialogs.
use crate::lifecycle::{self, Preferences};
use std::cell::{Cell, RefCell};
use std::mem::zeroed;
use std::ptr::{null, null_mut};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const BACKGROUND: i32 = 401;
pub const UPDATES: i32 = 402;
pub const AUTOSTART: i32 = 403;
const ACTION: i32 = 404;
const STATUS: i32 = 405;
const CANCEL: i32 = 406;
pub const ALL_USERS: i32 = 407;
const APPLY_UPDATE: i32 = 408;
#[derive(Clone, Copy, Eq, PartialEq)]
pub enum Mode {
    Install,
    Preferences,
    Uninstall,
}
struct Context {
    PendingInstall: RefCell<Option<PendingInstall>>,
    InstallScope: Cell<lifecycle::Scope>,
    Mode: Mode,
    Parent: HWND,
    Font: Cell<HFONT>,
    Brush: Cell<HBRUSH>,
    Installed: Cell<bool>,
    Busy: Cell<bool>,
    Claimed: Arc<AtomicBool>,
}
struct PendingInstall {
    Target: std::path::PathBuf,
    Process: lifecycle::ElevatedProcess,
    ResultFile: std::path::PathBuf,
    Directory: std::path::PathBuf,
}
fn IsInstallWorker(Args: &[String]) -> bool {
    Args.iter().any(|A| A == "--complete-install")
}
fn SetupPreferences(Args: &[String]) -> Preferences {
    Preferences {
        Background: Args.iter().any(|A| A == "--setup-background=true"),
        Updates: Args.iter().any(|A| A == "--setup-updates=true"),
        AutoStart: Args.iter().any(|A| A == "--setup-autostart=true"),
    }
}
fn ReadInstallResult(File: &std::path::Path) -> Result<(), String> {
    if std::fs::metadata(File).map_err(|_|"The administrator installer closed without reporting a result. Setup is still open; you can try again.")?.len()>16384{return Err("The installer returned an invalid result.".into());}
    let Value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(File).map_err(|E| E.to_string())?)
            .map_err(|_| "The installer returned an invalid result.")?;
    if Value["Installed"].as_bool() == Some(true) {
        Ok(())
    } else {
        Err(Value["Error"]
            .as_str()
            .unwrap_or("Installation did not complete.")
            .into())
    }
}
fn VerifyInstalledImage(Target: &std::path::Path) -> Result<(), String> {
    let Source = std::env::current_exe().map_err(|E| E.to_string())?;
    let Source =
        std::fs::read(Source).map_err(|E| format!("Could not read the setup image: {E}"))?;
    let Installed = std::fs::read(Target)
        .map_err(|E| format!("The installed application was not found: {E}"))?;
    if Source != Installed {
        return Err(
            "Setup did not find the expected installed application. Please try again.".into(),
        );
    }
    Ok(())
}
fn RunInstallWorker(Args: &[String]) -> Result<(), String> {
    RunInstallWorkerWith(Args, || {
        if lifecycle::IsAdministrator() {
            lifecycle::Install(SetupPreferences(Args), lifecycle::Scope::Machine).map(|_| ())
        } else {
            Err("Administrator approval was not granted. Installation did not run.".into())
        }
    })
}
fn RunInstallWorkerWith(
    Args: &[String],
    Install: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let File = Args
        .iter()
        .position(|A| A == "--setup-result")
        .and_then(|I| Args.get(I + 1))
        .map(std::path::PathBuf::from)
        .filter(|P| P.is_absolute() && P.file_name().is_some_and(|N| N == "SetupResult.json"))
        .ok_or("Missing installer result destination")?;
    let Result = Install();
    let Report = match &Result {
        Ok(()) => serde_json::json!({"Installed":true}),
        Err(E) => serde_json::json!({"Installed":false,"Error":E}),
    };
    lifecycle::AtomicWrite(&File, Report.to_string().as_bytes())?;
    Result
}
unsafe fn InstallFinished(Window: HWND, C: &Context, Result: Result<(), String>) {
    C.Busy.set(false);
    EnableWindow(GetDlgItem(Window, ACTION), 1);
    match Result {
        Ok(()) => {
            C.Installed.set(true);
            for Id in [BACKGROUND, UPDATES, AUTOSTART, ALL_USERS] {
                EnableWindow(GetDlgItem(Window, Id), 0);
            }
            let Scope = C.InstallScope.get();
            SetWindowTextW(
                GetDlgItem(Window, STATUS),
                Wide(&format!(
                    "Installed in {}. Your choices have been saved.",
                    lifecycle::InstallDirectoryFor(Scope)
                        .map(|P| P.display().to_string())
                        .unwrap_or_default()
                ))
                .as_ptr(),
            );
            SetWindowTextW(
                GetDlgItem(Window, ACTION),
                Wide(
                    if Scope == lifecycle::Scope::Machine && lifecycle::IsAdministrator() {
                        "Finish"
                    } else {
                        "Open PulseClick"
                    },
                )
                .as_ptr(),
            );
            SetWindowTextW(GetDlgItem(Window, CANCEL), Wide("Close").as_ptr());
        }
        Err(E) => {
            lifecycle::Log(&format!("[PulseClick:Setup] {E}"));
            SetWindowTextW(GetDlgItem(Window, STATUS), Wide(&E).as_ptr());
        }
    }
}
fn Wide(S: &str) -> Vec<u16> {
    S.encode_utf16().chain(Some(0)).collect()
}
unsafe fn ContextOf(Window: HWND) -> Option<&'static Context> {
    unsafe { (GetWindowLongPtrW(Window, GWLP_USERDATA) as *const Context).as_ref() }
}
unsafe extern "system" fn Proc(Window: HWND, Message: u32, W: usize, L: isize) -> isize {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
        Dispatch(Window, Message, W, L)
    })) {
        Ok(R) => R,
        Err(_) => {
            crate::lifecycle::Log("[PulseClick:Setup] Installer callback failed");
            unsafe {
                SetWindowTextW(
                    GetDlgItem(Window, STATUS),
                    Wide("Could not complete setup. Close this window and try again.").as_ptr(),
                );
            }
            0
        }
    }
}
unsafe fn Dispatch(Window: HWND, Message: u32, W: usize, L: isize) -> isize {
    unsafe {
        if Message == WM_NCCREATE {
            let Create = &*(L as *const CREATESTRUCTW);
            SetWindowLongPtrW(Window, GWLP_USERDATA, Create.lpCreateParams as isize);
            if let Some(C) = ContextOf(Window) {
                C.Claimed.store(true, Ordering::Release);
            }
        }
        let Some(C) = ContextOf(Window) else {
            return DefWindowProcW(Window, Message, W, L);
        };
        match Message {
            WM_CREATE => {
                C.Brush.set(CreateSolidBrush(crate::appearance::BACKGROUND));
                let Dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(Window).max(96) as i32;
                let Scale = |V: i32| V * Dpi / 96;
                let Font = CreateFontW(
                    -Scale(16),
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    0,
                    0,
                    CLEARTYPE_QUALITY as u32,
                    0,
                    Wide("Segoe UI").as_ptr(),
                );
                C.Font.set(Font);
                let Make = |Class: &str, Text: &str, Style: u32, Id: i32, X, Y, Width, Height| {
                    let Style = if Class == "BUTTON" && Style & 0xf <= 1 {
                        (Style & !0xf) | BS_OWNERDRAW as u32
                    } else {
                        Style
                    };
                    let H = CreateWindowExW(
                        0,
                        Wide(Class).as_ptr(),
                        Wide(Text).as_ptr(),
                        WS_CHILD | WS_VISIBLE | Style,
                        Scale(X),
                        Scale(Y),
                        Scale(Width),
                        Scale(Height),
                        Window,
                        Id as usize as HMENU,
                        GetModuleHandleW(null()),
                        null(),
                    );
                    SendMessageW(H, WM_SETFONT, Font as usize, 0);
                    crate::native::SetWindowTheme(
                        H as isize,
                        Wide("DarkMode_Explorer").as_ptr(),
                        null(),
                    );
                    H
                };
                let Title = match C.Mode {
                    Mode::Install => "Install PulseClick",
                    Mode::Preferences => "PulseClick preferences",
                    Mode::Uninstall => "Uninstall PulseClick",
                };
                Make("STATIC", Title, 0, 0, 24, 20, 480, 28);
                let P = Preferences::Load();
                if C.Mode != Mode::Uninstall {
                    for (Id, Text, Checked, Y) in [
                        (
                            BACKGROUND,
                            "Hide to the system tray when I close the window",
                            P.Background,
                            64,
                        ),
                        (UPDATES, "Download updates automatically", P.Updates, 106),
                        (
                            AUTOSTART,
                            "Start PulseClick when I sign in to Windows",
                            P.AutoStart,
                            148,
                        ),
                    ] {
                        let H = Make(
                            "BUTTON",
                            Text,
                            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                            Id,
                            24,
                            Y,
                            480,
                            28,
                        );
                        SendMessageW(
                            H,
                            BM_SETCHECK,
                            if Checked {
                                BST_CHECKED as usize
                            } else {
                                BST_UNCHECKED as usize
                            },
                            0,
                        );
                    }
                }
                if C.Mode == Mode::Install {
                    let Machine = std::env::args().any(|A| A == "--install-all-users");
                    let H = Make(
                        "BUTTON",
                        "Install for all users (requires administrator access)",
                        WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                        ALL_USERS,
                        24,
                        174,
                        480,
                        26,
                    );
                    SendMessageW(H, BM_SETCHECK, Machine as usize, 0);
                    EnableWindow(H, (!lifecycle::IsAdministrator() || !Machine) as i32);
                }
                let Note = if C.Mode == Mode::Uninstall {
                    "Your saved profiles and preferences will be kept."
                } else if C.Mode == Mode::Install {
                    "Unchecked installs just for you. Startup and tray choices apply to your Windows account."
                } else if lifecycle::CurrentScope() == lifecycle::Scope::Machine {
                    "Updates download automatically. Use Install update to approve replacement. Startup stays quiet."
                } else {
                    "Hiding keeps PulseClick available in the tray. Updates install when you exit. Startup runs quietly and never starts clicking."
                };
                Make("STATIC", Note, 0, 0, 24, 204, 480, 42);
                let Destination = lifecycle::InstallDirectory()
                    .map(|P| format!("Install folder: {}", P.display()))
                    .unwrap_or_else(|E| E);
                Make(
                    "STATIC",
                    if C.Mode == Mode::Install {
                        &Destination
                    } else {
                        "You can change these choices at any time. Profiles are kept when you uninstall."
                    },
                    0,
                    STATUS,
                    24,
                    250,
                    480,
                    64,
                );
                Make(
                    "BUTTON",
                    match C.Mode {
                        Mode::Install => "Install",
                        Mode::Preferences => "Save",
                        Mode::Uninstall => "Uninstall",
                    },
                    WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
                    ACTION,
                    244,
                    330,
                    160,
                    32,
                );
                if C.Mode == Mode::Preferences {
                    let Update = Make(
                        "BUTTON",
                        "Install update",
                        WS_TABSTOP | BS_PUSHBUTTON as u32,
                        APPLY_UPDATE,
                        24,
                        330,
                        150,
                        32,
                    );
                    EnableWindow(Update, lifecycle::HasStagedUpdate() as i32);
                }
                Make(
                    "BUTTON",
                    "Cancel",
                    WS_TABSTOP | BS_PUSHBUTTON as u32,
                    CANCEL,
                    414,
                    330,
                    90,
                    32,
                );
                0
            }
            WM_COMMAND => {
                let Id = (W & 0xffff) as i32;
                if Id == ALL_USERS {
                    let Scope = if SendMessageW(GetDlgItem(Window, ALL_USERS), BM_GETCHECK, 0, 0)
                        == BST_CHECKED as isize
                    {
                        lifecycle::Scope::Machine
                    } else {
                        lifecycle::Scope::User
                    };
                    if let Ok(Path) = lifecycle::InstallDirectoryFor(Scope) {
                        SetWindowTextW(
                            GetDlgItem(Window, STATUS),
                            Wide(&format!("Install folder: {}", Path.display())).as_ptr(),
                        );
                    }
                    return 0;
                }
                if Id == APPLY_UPDATE {
                    match lifecycle::StartMaintenanceWithConsent(true) {
                        Ok(()) => {
                            PostMessageW(C.Parent, lifecycle::EXIT_APP, 0, 0);
                            DestroyWindow(Window);
                        }
                        Err(E) => {
                            SetWindowTextW(GetDlgItem(Window, STATUS), Wide(&E).as_ptr());
                        }
                    }
                    return 0;
                }
                if Id == CANCEL {
                    if C.Busy.get() {
                        return 0;
                    }
                    DestroyWindow(Window);
                    return 0;
                }
                if Id != ACTION || C.Busy.replace(true) {
                    return 0;
                }
                EnableWindow(GetDlgItem(Window, ACTION), 0);
                if C.Installed.get() {
                    if C.InstallScope.get() == lifecycle::Scope::Machine
                        && lifecycle::IsAdministrator()
                    {
                        DestroyWindow(Window);
                        return 0;
                    }
                    let R = lifecycle::InstallDirectoryFor(C.InstallScope.get())
                        .and_then(|P| lifecycle::Launch(&P.join("PulseClick.exe"), false));
                    C.Busy.set(false);
                    EnableWindow(GetDlgItem(Window, ACTION), 1);
                    if let Err(E) = R {
                        SetWindowTextW(GetDlgItem(Window, STATUS), Wide(&E).as_ptr());
                    } else {
                        DestroyWindow(Window);
                    }
                    return 0;
                }
                let P = Preferences {
                    Background: SendMessageW(GetDlgItem(Window, BACKGROUND), BM_GETCHECK, 0, 0)
                        == BST_CHECKED as isize,
                    Updates: SendMessageW(GetDlgItem(Window, UPDATES), BM_GETCHECK, 0, 0)
                        == BST_CHECKED as isize,
                    AutoStart: SendMessageW(GetDlgItem(Window, AUTOSTART), BM_GETCHECK, 0, 0)
                        == BST_CHECKED as isize,
                };
                let Scope = if SendMessageW(GetDlgItem(Window, ALL_USERS), BM_GETCHECK, 0, 0)
                    == BST_CHECKED as isize
                {
                    lifecycle::Scope::Machine
                } else {
                    lifecycle::Scope::User
                };
                C.InstallScope.set(Scope);
                if C.Mode == Mode::Install
                    && Scope == lifecycle::Scope::Machine
                    && !lifecycle::IsAdministrator()
                {
                    if SetTimer(Window, 1, 200, None) == 0 {
                        InstallFinished(
                            Window,
                            C,
                            Err(
                                "Setup could not start its progress timer. Please try again."
                                    .into(),
                            ),
                        );
                        return 0;
                    }
                    let Result: Result<PendingInstall, String> = (|| {
                        let Target = lifecycle::InstallDirectoryFor(lifecycle::Scope::Machine)?
                            .join("PulseClick.exe");
                        let Sid = lifecycle::CurrentUserSid()?;
                        let Directory = lifecycle::DataDirectory().join("Setup").join(format!(
                            "{}-{}",
                            std::process::id(),
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map_err(|E| E.to_string())?
                                .as_nanos()
                        ));
                        std::fs::create_dir_all(&Directory).map_err(|E| E.to_string())?;
                        let ResultFile = Directory.join("SetupResult.json");
                        let Args=format!("--install-all-users --complete-install --setup-background={} --setup-updates={} --setup-autostart={} --setup-data-directory \"{}\" --setup-user-sid {Sid} --setup-user-shortcut \"{}\" --setup-result \"{}\"",P.Background,P.Updates,P.AutoStart,lifecycle::DataDirectory().display(),lifecycle::UserShortcut()?.display(),ResultFile.display());
                        let Process = lifecycle::ElevateTracked(
                            &std::env::current_exe().map_err(|E| E.to_string())?,
                            &Args,
                        )?;
                        Ok(PendingInstall {
                            Target,
                            Process,
                            ResultFile,
                            Directory,
                        })
                    })();
                    match Result {
                        Ok(Pending) => {
                            *C.PendingInstall.borrow_mut() = Some(Pending);
                            for Id in [CANCEL, BACKGROUND, UPDATES, AUTOSTART, ALL_USERS] {
                                EnableWindow(GetDlgItem(Window, Id), 0);
                            }
                            SetWindowTextW(
                                GetDlgItem(Window, STATUS),
                                Wide("Installing for all users. This window will show the result.")
                                    .as_ptr(),
                            );
                        }
                        Err(E) => {
                            KillTimer(Window, 1);
                            C.Busy.set(false);
                            EnableWindow(GetDlgItem(Window, ACTION), 1);
                            SetWindowTextW(GetDlgItem(Window, STATUS), Wide(&E).as_ptr());
                        }
                    }
                    return 0;
                }
                let Result = match C.Mode {
                    Mode::Install => lifecycle::Install(P, Scope).map(|_| ()),
                    Mode::Preferences => std::env::current_exe()
                        .map_err(|E| E.to_string())
                        .and_then(|Exe| P.Save(&Exe)),
                    Mode::Uninstall => lifecycle::BeginUninstall(),
                };
                C.Busy.set(false);
                EnableWindow(GetDlgItem(Window, ACTION), 1);
                match Result {
                    Ok(()) => {
                        if C.Mode == Mode::Install {
                            InstallFinished(Window, C, Ok(()));
                            return 0;
                        } else {
                            if !C.Parent.is_null() {
                                PostMessageW(C.Parent, lifecycle::PREFERENCES_CHANGED, 0, 0);
                            }
                            DestroyWindow(Window);
                        }
                    }
                    Err(E) => {
                        crate::lifecycle::Log(&format!("[PulseClick:Setup] {E}"));
                        SetWindowTextW(GetDlgItem(Window, STATUS), Wide(&E).as_ptr());
                    }
                }
                0
            }
            WM_CLOSE => {
                if C.Busy.get() {
                    return 0;
                }
                DestroyWindow(Window);
                0
            }
            WM_TIMER if W == 1 => {
                let Done = {
                    let Pending = C.PendingInstall.borrow();
                    Pending.as_ref().map(|P| P.Process.Finished())
                };
                if let Some(Result) = Done {
                    if !matches!(Result, Ok(false)) {
                        KillTimer(Window, 1);
                        let Pending = C.PendingInstall.borrow_mut().take();
                        if let Some(Pending) = Pending {
                            let Result = Result
                                .and_then(|_| ReadInstallResult(&Pending.ResultFile))
                                .and_then(|_| VerifyInstalledImage(&Pending.Target));
                            let _ = std::fs::remove_file(&Pending.ResultFile);
                            let _ = std::fs::remove_dir(&Pending.Directory);
                            EnableWindow(GetDlgItem(Window, CANCEL), 1);
                            if Result.is_err() {
                                for Id in [BACKGROUND, UPDATES, AUTOSTART, ALL_USERS] {
                                    EnableWindow(GetDlgItem(Window, Id), 1);
                                }
                            }
                            InstallFinished(Window, C, Result);
                        }
                    }
                }
                0
            }
            WM_DRAWITEM => {
                let Item = &*(L as *const crate::native::DRAWITEMSTRUCT);
                if Item.Kind == 4 {
                    crate::appearance::DrawButton(
                        Item.Window,
                        Item.Dc,
                        Item.Rect,
                        Item.State,
                        C.Font.get() as isize,
                        false,
                    );
                    return 1;
                }
                DefWindowProcW(Window, Message, W, L)
            }
            WM_NOTIFY => {
                let Header = &*(L as *const crate::native::NMHDR);
                if Header.Code == (-12i32) as u32 {
                    let Draw = &*(L as *const crate::native::NMCUSTOMDRAW);
                    if Draw.Stage == 1
                        && GetWindowLongW(Header.Window as HWND, GWL_STYLE) & 0xf == 3
                    {
                        crate::appearance::DrawButton(
                            Header.Window,
                            Draw.Dc,
                            Draw.Rect,
                            Draw.State,
                            C.Font.get() as isize,
                            true,
                        );
                        return 4;
                    }
                }
                DefWindowProcW(Window, Message, W, L)
            }
            WM_ERASEBKGND => {
                let mut R = zeroed();
                GetClientRect(Window, &mut R);
                FillRect(W as HDC, &R, C.Brush.get());
                1
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORBTN | WM_CTLCOLORDLG => {
                SetTextColor(W as HDC, crate::appearance::TEXT);
                SetBkColor(W as HDC, crate::appearance::BACKGROUND);
                SetBkMode(W as HDC, TRANSPARENT as i32);
                C.Brush.get() as isize
            }
            WM_NCDESTROY => {
                let Pointer = GetWindowLongPtrW(Window, GWLP_USERDATA) as *mut Context;
                SetWindowLongPtrW(Window, GWLP_USERDATA, 0);
                let Root = C.Parent.is_null();
                let Font = C.Font.get();
                if !Font.is_null() {
                    DeleteObject(Font);
                }
                if !C.Brush.get().is_null() {
                    DeleteObject(C.Brush.get());
                }
                drop(Box::from_raw(Pointer));
                if Root {
                    PostQuitMessage(0);
                }
                DefWindowProcW(Window, Message, W, L)
            }
            _ => DefWindowProcW(Window, Message, W, L),
        }
    }
}
pub fn Open(Parent: HWND, Mode: Mode) -> Result<HWND, String> {
    OpenWithVisibility(Parent, Mode, true)
}
pub fn OpenWithVisibility(Parent: HWND, Mode: Mode, Visible: bool) -> Result<HWND, String> {
    unsafe {
        let ClassName = Wide(match Mode {
            Mode::Install => "PulseClickSetup",
            Mode::Preferences => "PulseClickPreferences",
            Mode::Uninstall => "PulseClickUninstall",
        });
        if Visible {
            let Existing = FindWindowW(ClassName.as_ptr(), null());
            if !Existing.is_null() {
                ShowWindow(Existing, SW_RESTORE);
                SetForegroundWindow(Existing);
                return Ok(Existing);
            }
        }
        let Class = WNDCLASSW {
            hIcon: LoadIconW(GetModuleHandleW(null()), 1usize as *const u16),
            lpfnWndProc: Some(Proc),
            hInstance: GetModuleHandleW(null()),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: (COLOR_BTNFACE + 1) as HBRUSH,
            lpszClassName: ClassName.as_ptr(),
            ..zeroed()
        };
        if RegisterClassW(&Class) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
            return Err("Cannot create setup controls".into());
        }
        let Claimed = Arc::new(AtomicBool::new(false));
        let Context = Box::new(Context {
            PendingInstall: RefCell::new(None),
            InstallScope: Cell::new(lifecycle::CurrentScope()),
            Mode,
            Parent,
            Font: Cell::new(null_mut()),
            Brush: Cell::new(null_mut()),
            Installed: Cell::new(false),
            Busy: Cell::new(false),
            Claimed: Arc::clone(&Claimed),
        });
        let Pointer = Box::into_raw(Context);
        let Window = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            ClassName.as_ptr(),
            Wide("PulseClick").as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            550,
            420,
            Parent,
            null_mut(),
            GetModuleHandleW(null()),
            Pointer.cast(),
        );
        if Window.is_null() {
            // WM_NCDESTROY releases the context if creation reached it.
            if !Claimed.load(Ordering::Acquire) {
                drop(Box::from_raw(Pointer));
            }
            return Err("Cannot open setup window".into());
        }
        let Dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(Window).max(96) as i32;
        SetWindowPos(
            Window,
            null_mut(),
            0,
            0,
            550 * Dpi / 96,
            420 * Dpi / 96,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let Dark = 1i32;
        crate::native::DwmSetWindowAttribute(Window as isize, 20, &Dark, 4);
        if Visible {
            ShowWindow(Window, SW_SHOWNORMAL);
        }
        Ok(Window)
    }
}
pub fn Run(Mode: Mode) -> Result<(), String> {
    unsafe {
        let Window = Open(null_mut(), Mode)?;
        let mut Message: MSG = zeroed();
        while IsWindow(Window) != 0 {
            let Result = GetMessageW(&mut Message, null_mut(), 0, 0);
            if Result < 0 {
                return Err("Setup message loop failed".into());
            }
            if Result == 0 {
                break;
            }
            if IsDialogMessageW(Window, &Message) == 0 {
                TranslateMessage(&Message);
                DispatchMessageW(&Message);
            }
        }
        Ok(())
    }
}
pub fn Route() -> Result<bool, String> {
    let Args = std::env::args().collect::<Vec<_>>();
    if IsInstallWorker(&Args) {
        RunInstallWorker(&Args)?;
        return Ok(true);
    }
    if Args.iter().any(|A| A == "--prepare-machine-maintenance") {
        lifecycle::PrepareMachineMaintenance()?;
        return Ok(true);
    }
    if Args.iter().any(|A| A == "--apply-maintenance") {
        lifecycle::ApplyMaintenance()?;
        return Ok(true);
    }
    if Args.iter().any(|A| A == "--uninstall") {
        if lifecycle::CurrentScope() == lifecycle::Scope::Machine && !lifecycle::IsAdministrator() {
            let Sid = lifecycle::CurrentUserSid()?;
            lifecycle::Elevate(
                &std::env::current_exe().map_err(|E| E.to_string())?,
                &format!(
                    "--uninstall --setup-data-directory \"{}\" --setup-user-sid {Sid} --setup-user-shortcut \"{}\"",
                    lifecycle::DataDirectory().display(),lifecycle::UserShortcut()?.display()
                ),
            )?;
            return Ok(true);
        }
        Run(Mode::Uninstall)?;
        return Ok(true);
    }
    let Setup = std::env::current_exe().is_ok_and(|P| IsSetup(&P));
    if Setup
        || Args
            .iter()
            .any(|A| A == "--install" || A == "--install-all-users")
    {
        Run(Mode::Install)?;
        return Ok(true);
    }
    lifecycle::MigrateLegacy()
}
fn IsSetup(Path: &std::path::Path) -> bool {
    let Some(Stem) = Path.file_stem() else {
        return false;
    };
    let Name = Stem.to_string_lossy().to_ascii_lowercase();
    Name.strip_prefix("pulseclicksetup")
        .is_some_and(|Suffix| Suffix.is_empty() || Suffix.starts_with([' ', '-', '_', '(']))
}
#[cfg(test)]
mod Tests {
    use super::*;
    #[test]
    fn WorkerCompletesWithOriginalWindowPresent() {
        use std::{os::windows::process::CommandExt, path::PathBuf};
        if let Some(Directory) = std::env::var_os("PULSECLICK_SETUP_WORKER_TEST") {
            let Directory = PathBuf::from(Directory);
            let Args = vec![
                "PulseClickSetup (2).exe".into(),
                "--complete-install".into(),
                "--setup-result".into(),
                Directory
                    .join("SetupResult.json")
                    .to_string_lossy()
                    .into_owned(),
            ];
            assert!(IsInstallWorker(&Args));
            unsafe {
                assert!(
                    !FindWindowW(Wide("PulseClickSetup").as_ptr(), null()).is_null(),
                    "The original setup window must still exist"
                );
            }
            let Error = std::env::var_os("PULSECLICK_SETUP_WORKER_ERROR").is_some();
            let Result = RunInstallWorkerWith(&Args, || {
                if Error {
                    return Err("Could not copy application: access denied (test).".into());
                }
                let Target = Directory.join("qck/PulseClick/PulseClick.exe");
                std::fs::create_dir_all(Target.parent().unwrap()).map_err(|E| E.to_string())?;
                std::fs::copy(std::env::current_exe().unwrap(), Target)
                    .map_err(|E| E.to_string())?;
                Ok(())
            });
            assert_eq!(Result.is_err(), Error);
            return;
        }
        for Error in [false, true] {
            unsafe {
                let Directory = std::env::temp_dir().join(format!(
                    "PulseClick-HandoffTest-{}-{Error}",
                    std::process::id()
                ));
                std::fs::create_dir_all(&Directory).unwrap();
                let Window = OpenWithVisibility(null_mut(), Mode::Install, false).unwrap();
                let C = ContextOf(Window).unwrap();
                C.InstallScope.set(lifecycle::Scope::Machine);
                C.Busy.set(true);
                let mut Command = std::process::Command::new(std::env::current_exe().unwrap());
                Command
                    .args([
                        "--exact",
                        "setup::Tests::WorkerCompletesWithOriginalWindowPresent",
                        "--test-threads=1",
                    ])
                    .env("PULSECLICK_SETUP_WORKER_TEST", &Directory)
                    .creation_flags(0x08000000)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null());
                if Error {
                    Command.env("PULSECLICK_SETUP_WORKER_ERROR", "1");
                }
                let mut Child = Command.spawn().unwrap();
                let Process = lifecycle::ElevatedProcess::TrackProcess(Child.id()).unwrap();
                let Target = Directory.join("qck/PulseClick/PulseClick.exe");
                *C.PendingInstall.borrow_mut() = Some(PendingInstall {
                    Process,
                    Target: Target.clone(),
                    ResultFile: Directory.join("SetupResult.json"),
                    Directory: Directory.clone(),
                });
                assert!(
                    Child.wait().unwrap().success(),
                    "The worker test process failed"
                );
                Dispatch(Window, WM_TIMER, 1, 0);
                assert_ne!(IsWindow(Window), 0, "The original setup must stay open");
                assert!(C.PendingInstall.borrow().is_none());
                assert!(!C.Busy.get());
                assert_eq!(C.Installed.get(), !Error);
                if Error {
                    let mut Text = [0u16; 512];
                    let Count = GetWindowTextW(GetDlgItem(Window, STATUS), Text.as_mut_ptr(), 512);
                    assert!(
                        String::from_utf16_lossy(&Text[..Count as usize]).contains("access denied")
                    );
                } else {
                    assert!(Target.exists());
                    std::fs::remove_file(&Target).unwrap();
                    std::fs::remove_dir(Target.parent().unwrap()).unwrap();
                    std::fs::remove_dir(Directory.join("qck")).unwrap();
                    std::fs::remove_dir(&Directory).unwrap();
                }
                DestroyWindow(Window);
            }
        }
    }
    #[test]
    fn MissingWorkerResultIsAnError() {
        assert!(
            ReadInstallResult(&std::env::temp_dir().join("PulseClick-no-worker-result.json"))
                .is_err()
        );
    }
    #[test]
    fn DownloadRenamesStillOpenSetup() {
        for Name in [
            "PulseClickSetup.exe",
            "PulseClickSetup (2).exe",
            "PulseClickSetup-1.exe",
            "PULSECLICKSETUP (10).EXE",
            "PulseClickSetup_2.exe",
        ] {
            assert!(IsSetup(std::path::Path::new(Name)), "{Name}");
        }
        for Name in [
            "PulseClick.exe",
            "PulseClickMaintenance.exe",
            "PulseClickSetupHelper.exe",
        ] {
            assert!(!IsSetup(std::path::Path::new(Name)), "{Name}");
        }
    }
}

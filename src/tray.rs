use crate::native::Wide;
use std::{mem::zeroed, ptr::null, sync::OnceLock};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::{Shell::*, WindowsAndMessaging::*},
};

pub const CALLBACK: u32 = WM_APP + 90;
pub const OPEN: u32 = 0x2101;
pub const STOP: u32 = 0x2102;
pub const SETTINGS: u32 = 0x2103;
pub const EXIT: u32 = 0x2104;
pub const SHOW: u32 = WM_APP + 91;
static TASKBAR: OnceLock<u32> = OnceLock::new();
pub fn TaskbarMessage() -> u32 {
    *TASKBAR.get_or_init(|| unsafe { RegisterWindowMessageW(Wide("TaskbarCreated").as_ptr()) })
}

pub struct Tray {
    Data: NOTIFYICONDATAW,
    LastStatus: String,
}
impl Tray {
    pub fn New(Window: isize) -> Result<Self, String> {
        unsafe {
            let mut Data: NOTIFYICONDATAW = zeroed();
            Data.cbSize = std::mem::size_of_val(&Data) as u32;
            Data.hWnd = Window as HWND;
            Data.uID = 1;
            Data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            Data.uCallbackMessage = CALLBACK;
            Data.hIcon = LoadIconW(
                windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()),
                1usize as *const u16,
            );
            let Text = Wide("PulseClick | Ready");
            Data.szTip[..Text.len()].copy_from_slice(&Text);
            let mut Icon = Self {
                Data,
                LastStatus: "Ready".into(),
            };
            Icon.Readd()?;
            TaskbarMessage();
            Ok(Icon)
        }
    }
    pub fn Readd(&mut self) -> Result<(), String> {
        unsafe {
            if Shell_NotifyIconW(NIM_ADD, &self.Data) == 0 {
                return Err(
                    "The tray icon could not be created. PulseClick will stay visible.".into(),
                );
            }
            self.Data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &self.Data);
            Ok(())
        }
    }
    pub fn Status(&mut self, State: &str) {
        if self.LastStatus == State {
            return;
        }
        self.LastStatus = State.into();
        unsafe {
            self.Data.szTip.fill(0);
            let Text = Wide(&format!("PulseClick | {State}"));
            let N = Text.len().min(127);
            self.Data.szTip[..N].copy_from_slice(&Text[..N]);
            Shell_NotifyIconW(NIM_MODIFY, &self.Data);
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            Shell_NotifyIconW(NIM_DELETE, &self.Data);
        }
    }
}
pub fn Show(Window: isize) {
    unsafe {
        ShowWindow(Window as HWND, SW_RESTORE);
        SetForegroundWindow(Window as HWND);
    }
}
pub fn ShowExisting() {
    unsafe {
        let Window = FindWindowW(Wide("PulseClickWindow").as_ptr(), null());
        if !Window.is_null() {
            ShowWindow(Window, SW_RESTORE);
            SetForegroundWindow(Window);
        }
    }
}
pub fn Menu(Window: isize) {
    unsafe {
        let Menu = CreatePopupMenu();
        if Menu.is_null() {
            return;
        }
        for (Id, Text) in [
            (OPEN, "Open PulseClick"),
            (STOP, "Stop clicking"),
            (SETTINGS, "Settings"),
            (EXIT, "Exit PulseClick"),
        ] {
            AppendMenuW(Menu, MF_STRING, Id as usize, Wide(Text).as_ptr());
        }
        let mut Point = zeroed();
        GetCursorPos(&mut Point);
        SetForegroundWindow(Window as HWND);
        let Choice = TrackPopupMenuEx(
            Menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            Point.x,
            Point.y,
            Window as HWND,
            null(),
        );
        DestroyMenu(Menu);
        PostMessageW(Window as HWND, WM_NULL, 0, 0);
        if Choice > 0 {
            PostMessageW(Window as HWND, WM_COMMAND, Choice as usize, 0);
        }
    }
}

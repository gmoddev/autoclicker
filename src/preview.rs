//! Offscreen rendering for the native UI test; never captures or activates the desktop.
use crate::native::*;
use std::ffi::c_void;

#[repr(C)]
struct BitmapHeader {
    Size: u32,
    Width: i32,
    Height: i32,
    Planes: u16,
    Bits: u16,
    Compression: u32,
    ImageSize: u32,
    XPels: i32,
    YPels: i32,
    Colors: u32,
    Important: u32,
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(Dc: isize) -> isize;
    fn DeleteDC(Dc: isize) -> i32;
    fn CreateDIBSection(
        Dc: isize,
        Info: *const BitmapHeader,
        Usage: u32,
        Bits: *mut *mut c_void,
        Section: isize,
        Offset: u32,
    ) -> isize;
    fn GdiFlush() -> i32;
}
pub unsafe fn Render(Window: HWND, File: &str) {
    let mut Rect = RECT::default();
    GetClientRect(Window, &mut Rect);
    let Width = Rect.Right;
    let Height = Rect.Bottom;
    let Bytes = (Width * Height * 4) as u32;
    let Header = BitmapHeader {
        Size: 40,
        Width,
        Height: -Height,
        Planes: 1,
        Bits: 32,
        Compression: 0,
        ImageSize: Bytes,
        XPels: 3780,
        YPels: 3780,
        Colors: 0,
        Important: 0,
    };
    let Dc = CreateCompatibleDC(0);
    assert_ne!(Dc, 0);
    let mut Bits = std::ptr::null_mut();
    let Bitmap = CreateDIBSection(Dc, &Header, 0, &mut Bits, 0, 0);
    assert_ne!(Bitmap, 0);
    let Old = SelectObject(Dc, Bitmap);
    let Brush = CreateSolidBrush(crate::appearance::BACKGROUND);
    FillRect(Dc, &Rect, Brush);
    DeleteObject(Brush);
    let mut Bounds = RECT::default();
    GetWindowRect(Window, &mut Bounds);
    let mut Origin = POINT::default();
    ClientToScreen(Window, &mut Origin);
    SetViewportOrgEx(
        Dc,
        Bounds.Left - Origin.X,
        Bounds.Top - Origin.Y,
        std::ptr::null_mut(),
    );
    SendMessageW(Window, 0x317, Dc as usize, 0x1c);
    GdiFlush();
    let mut Output = Vec::new();
    Output.extend_from_slice(b"BM");
    Output.extend_from_slice(&(54 + Bytes).to_le_bytes());
    Output.extend_from_slice(&[0; 4]);
    Output.extend_from_slice(&54u32.to_le_bytes());
    Output.extend_from_slice(std::slice::from_raw_parts(
        &Header as *const _ as *const u8,
        40,
    ));
    Output.extend_from_slice(std::slice::from_raw_parts(
        Bits as *const u8,
        Bytes as usize,
    ));
    std::fs::create_dir_all("TestResults").unwrap();
    std::fs::write(File, Output).unwrap();
    SelectObject(Dc, Old);
    DeleteObject(Bitmap);
    DeleteDC(Dc);
}

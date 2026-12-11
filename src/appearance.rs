use crate::native::*;

// COLORREF is 0x00BBGGRR. Keep colors shared by every native control.
pub const BACKGROUND: u32 = 0x00181310;
pub const SURFACE: u32 = 0x00261e19;
pub const BORDER: u32 = 0x00493d34;
pub const TEXT: u32 = 0x00f7f1ed;
pub const MUTED: u32 = 0x00b8a89b;
const ACCENT: u32 = 0x00b16b38;
const STOP: u32 = 0x0054439c;

pub unsafe fn DrawCombo(Item: &DRAWITEMSTRUCT, Font: isize) {
    let Editing = Item.State & 0x1000 != 0;
    Fill(
        Item.Dc,
        &Item.Rect,
        if Item.State & 1 != 0 && !Editing {
            ACCENT
        } else {
            SURFACE
        },
    );
    let Index = if Item.ItemId == u32::MAX {
        SendMessageW(Item.Window, 0x147, 0, 0)
    } else {
        Item.ItemId as isize
    };
    if Index < 0 {
        return;
    }
    let Length = SendMessageW(Item.Window, 0x149, Index as usize, 0);
    if !(0..1024).contains(&Length) {
        return;
    }
    let mut Buffer = vec![0u16; Length as usize + 1];
    SendMessageW(
        Item.Window,
        0x148,
        Index as usize,
        Buffer.as_mut_ptr() as isize,
    );
    let Old = SelectObject(Item.Dc, Font);
    SetBkMode(Item.Dc, 1);
    SetTextColor(
        Item.Dc,
        if IsWindowEnabled(Item.Window) == 0 {
            MUTED
        } else {
            TEXT
        },
    );
    let mut Rect = Item.Rect;
    Rect.Left += 7;
    DrawTextW(
        Item.Dc,
        Buffer.as_ptr(),
        Length as i32,
        &mut Rect,
        0x24 | 0x800,
    );
    if Item.State & 0x10 != 0 {
        DrawFocusRect(Item.Dc, &Item.Rect);
    }
    SelectObject(Item.Dc, Old);
}

pub unsafe extern "system" fn ComboProc(
    Window: HWND,
    Message: u32,
    W: usize,
    L: isize,
    _Id: usize,
    Font: usize,
) -> isize {
    let Result = DefSubclassProc(Window, Message, W, L);
    // Paint the closed field explicitly as themed Windows combo painting varies
    // between Windows versions and does not reliably use the supplied text color.
    if matches!(Message, 0xf | 0x317 | 0x318) {
        let Dc = if Message == 0xf {
            GetDC(Window)
        } else {
            W as isize
        };
        if Dc != 0 {
            let mut Rect = RECT::default();
            GetClientRect(Window, &mut Rect);
            Rect.Left += 2;
            Rect.Top += 2;
            Rect.Right -= 24;
            Rect.Bottom -= 2;
            DrawCombo(
                &DRAWITEMSTRUCT {
                    Kind: 3,
                    Id: GetDlgCtrlID(Window) as u32,
                    ItemId: u32::MAX,
                    Action: 1,
                    State: 0x1000,
                    Window,
                    Dc,
                    Rect,
                    Data: 0,
                },
                Font as isize,
            );
            if Message == 0xf {
                ReleaseDC(Window, Dc);
            }
        }
    }
    Result
}

unsafe fn Fill(Dc: isize, Rect: &RECT, Color: u32) {
    let Brush = CreateSolidBrush(Color);
    FillRect(Dc, Rect, Brush);
    DeleteObject(Brush);
}
unsafe fn Frame(Dc: isize, Rect: &RECT, Color: u32) {
    let Brush = CreateSolidBrush(Color);
    FrameRect(Dc, Rect, Brush);
    DeleteObject(Brush);
}
pub unsafe fn DrawButton(
    Window: HWND,
    Dc: isize,
    Rect: RECT,
    State: u32,
    Font: isize,
    Check: bool,
) {
    let Id = GetDlgCtrlID(Window);
    let Disabled = IsWindowEnabled(Window) == 0;
    let Pressed = State & 1 != 0;
    let Focused = GetFocus() == Window || State & 0x10 != 0;
    Fill(
        Dc,
        &Rect,
        if Check {
            BACKGROUND
        } else if Disabled {
            SURFACE
        } else if Id == crate::START {
            ACCENT
        } else if Id == crate::STOP {
            STOP
        } else if Pressed {
            BORDER
        } else {
            SURFACE
        },
    );
    if !Check {
        Frame(Dc, &Rect, if Focused { 0x00fa8b60 } else { BORDER });
    }
    let mut Label = Rect;
    let OldFont = SelectObject(Dc, Font);
    SetBkMode(Dc, 1);
    SetTextColor(Dc, if Disabled { MUTED } else { TEXT });
    if Check {
        let Checked = SendMessageW(Window, 0xf0, 0, 0) == 1;
        let Box = RECT {
            Left: Rect.Left + 1,
            Top: Rect.Top + 4,
            Right: Rect.Left + 17,
            Bottom: Rect.Top + 20,
        };
        Fill(Dc, &Box, if Checked { ACCENT } else { SURFACE });
        Frame(Dc, &Box, if Focused { 0x00fa8b60 } else { MUTED });
        if Checked {
            let mut Mark = Box;
            SetTextColor(Dc, TEXT);
            DrawTextW(Dc, Wide("✓").as_ptr(), -1, &mut Mark, 0x25);
        }
        Label.Left += 25;
    }
    let mut Buffer = [0u16; 256];
    let Length = GetWindowTextW(Window, Buffer.as_mut_ptr(), 256);
    DrawTextW(
        Dc,
        Buffer.as_ptr(),
        Length,
        &mut Label,
        0x20 | 0x4 | 0x800 | if Check { 0 } else { 1 },
    );
    if Focused && !Disabled {
        let R = RECT {
            Left: Rect.Left + 3,
            Top: Rect.Top + 3,
            Right: Rect.Right - 3,
            Bottom: Rect.Bottom - 3,
        };
        DrawFocusRect(Dc, &R);
    }
    SelectObject(Dc, OldFont);
}

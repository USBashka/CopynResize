use rusterize::{Rect, Viewport};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            Controls::*,
            Input::KeyboardAndMouse::{GetFocus, GetKeyState, SetFocus},
            Shell::{DefSubclassProc, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
};
pub const READY: u32 = WM_APP + 10;
pub const REDRAW: u32 = WM_APP + 11;
pub const RESTORE: u32 = WM_APP + 12;
const OPEN_HISTORY: u32 = WM_APP + 13;
pub const BUILD_HISTORY: u32 = WM_APP + 14;
pub const PICK_HISTORY: u32 = WM_APP + 15;
pub const PARENT: usize = 0;
pub const NAME: usize = 1;
pub const HEIGHT: usize = 2;
pub const QUALITY: usize = 3;

pub const PHOTO_OFFSET: f32 = 74.;
pub const ARROW: f32 = 38.;
pub fn boxes(width: f32, photos: bool) -> [Rect; 4] {
    let numeric_y = 267. - if photos { PHOTO_OFFSET } else { 0. };
    [
        Rect::new(26., 115., width - 164., 38.),
        Rect::new(26., 190., width - 52., 38.),
        Rect::new(26., numeric_y, 155., 38.),
        Rect::new(width - 106., numeric_y, 80., 38.),
    ]
}

unsafe extern "system" fn edit_proc(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    field: usize,
    parent: usize,
) -> LRESULT {
    let hwnd = HWND(parent as _);
    if field == PARENT && msg == OPEN_HISTORY {
        // Dispatch the native popup from the child, outside Rusterize's event borrow.
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r).is_ok() && IsWindowVisible(h).as_bool() {
            let menu = HMENU(SendMessageW(hwnd, BUILD_HISTORY, None, None).0 as _);
            if !menu.is_invalid() {
                let dpi = windows::Win32::UI::HiDpi::GetDpiForWindow(h) as f32 / 96.;
                let selected = TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_NONOTIFY | TPM_LEFTALIGN,
                    r.left - (11. * dpi).round() as i32,
                    r.bottom + (10. * dpi).round() as i32,
                    None,
                    hwnd,
                    None,
                );
                let _ = DestroyMenu(menu);
                let _ = PostMessageW(
                    Some(hwnd),
                    PICK_HISTORY,
                    WPARAM(selected.0 as usize),
                    LPARAM(0),
                );
            }
        }
        return LRESULT(0);
    }
    if (msg == WM_KEYDOWN && w.0 == 0x73) || (msg == WM_SYSKEYDOWN && w.0 == 0x28) {
        if l.0 & (1 << 30) == 0 {
            if let Ok(path) = GetDlgItem(Some(hwnd), 101) {
                let _ = PostMessageW(Some(path), OPEN_HISTORY, WPARAM(0), LPARAM(0));
            }
        }
        return LRESULT(0);
    }
    if msg == WM_KEYDOWN {
        if matches!(w.0, 9 | 13 | 27) {
            let _ = PostMessageW(Some(hwnd), WM_KEYDOWN, w, l);
            return LRESULT(0);
        }
        if w.0 == 65 && GetKeyState(17) < 0 {
            SendMessageW(h, EM_SETSEL, Some(WPARAM(0)), Some(LPARAM(-1)));
            return LRESULT(0);
        }
    }
    if msg == WM_CHAR && matches!(w.0, 1 | 9 | 13 | 27) {
        return LRESULT(0);
    }
    let result = DefSubclassProc(h, msg, w, l);
    if matches!(msg, WM_SETFOCUS | WM_KILLFOCUS) {
        let _ = PostMessageW(Some(hwnd), REDRAW, WPARAM(0), LPARAM(0));
    }
    result
}

#[derive(Default)]
pub struct Edits {
    pub parent: HWND,
    fields: [HWND; 4],
    pub font: HFONT,
    pub menu_brush: HBRUSH,
    scale: f32,
    pub visible: bool,
    pub photos: bool,
}
impl Edits {
    pub fn create(&mut self, parent: HWND) -> windows::core::Result<()> {
        self.parent = parent;
        unsafe {
            let style = GetWindowLongPtrW(parent, GWL_STYLE);
            SetWindowLongPtrW(parent, GWL_STYLE, style | WS_CLIPCHILDREN.0 as isize);
            let instance = GetModuleHandleW(None)?;
            for (id, size) in [(ICON_SMALL, 16), (ICON_BIG, 32)] {
                if let Ok(icon) = LoadImageW(
                    Some(instance.into()),
                    PCWSTR(1_usize as _),
                    IMAGE_ICON,
                    size,
                    size,
                    LR_SHARED,
                ) {
                    SendMessageW(
                        parent,
                        WM_SETICON,
                        Some(WPARAM(id as usize)),
                        Some(LPARAM(icon.0 as isize)),
                    );
                }
            }
            for (i, h) in self.fields.iter_mut().enumerate() {
                let flags = ES_AUTOHSCROLL | if i >= HEIGHT { ES_NUMBER } else { 0 };
                *h = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("EDIT"),
                    None,
                    WS_CHILD | WS_TABSTOP | WINDOW_STYLE(flags as u32),
                    0,
                    0,
                    1,
                    1,
                    Some(parent),
                    Some(HMENU((i + 101) as _)),
                    Some(instance.into()),
                    None,
                )?;
                let _ = SetWindowSubclass(*h, Some(edit_proc), i, parent.0 as usize);
                SendMessageW(
                    *h,
                    EM_SETLIMITTEXT,
                    Some(WPARAM([32760, 255, 5, 3][i])),
                    None,
                );
            }
            self.post(READY);
        }
        Ok(())
    }
    pub fn post(&self, msg: u32) {
        unsafe {
            let _ = PostMessageW(Some(self.parent), msg, WPARAM(0), LPARAM(0));
        }
    }
    pub fn history(&self) {
        unsafe {
            let _ = PostMessageW(
                Some(self.fields[PARENT]),
                OPEN_HISTORY,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
    pub fn layout(&mut self, v: Viewport) {
        if self.parent.is_invalid() {
            return;
        }
        unsafe {
            let px = |n: f32| (v.scale * n).round() as i32;
            if v.scale != self.scale {
                self.scale = v.scale;
                let old = self.font;
                self.font = CreateFontW(
                    -px(15.),
                    0,
                    0,
                    0,
                    400,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    0,
                    w!("Segoe UI"),
                );
                for h in self.fields {
                    SendMessageW(
                        h,
                        WM_SETFONT,
                        Some(WPARAM(self.font.0 as usize)),
                        Some(LPARAM(1)),
                    );
                    SendMessageW(h, EM_SETMARGINS, Some(WPARAM(3)), Some(LPARAM(0)));
                }
                if !old.is_invalid() {
                    let _ = DeleteObject(old.into());
                }
            }
            for (i, area) in boxes(v.size.width, self.photos).into_iter().enumerate() {
                let end = match i {
                    PARENT => ARROW + 5.,
                    HEIGHT => 57.,
                    QUALITY => 34.,
                    _ => 10.,
                };
                let _ = MoveWindow(
                    self.fields[i],
                    px(area.x + 11.),
                    px(area.y + 9.),
                    px(area.width - 11. - end),
                    px(21.),
                    true,
                );
            }
        }
    }
    pub fn show(&mut self, show: bool) {
        if self.visible == show {
            return;
        }
        self.visible = show;
        unsafe {
            if !show {
                let _ = SetFocus(Some(self.parent));
            }
            for (i, h) in self.fields.iter().enumerate() {
                let visible = show && !(self.photos && i == NAME);
                let _ = ShowWindow(*h, if visible { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }
    pub fn focused(&self) -> Option<usize> {
        let now = unsafe { GetFocus() };
        self.fields
            .iter()
            .position(|&h| h == now && !h.is_invalid())
    }
    pub fn focus(&self, id: usize, select: bool) {
        if !self.visible {
            return;
        }
        unsafe {
            let h = self.fields[id];
            let _ = SetFocus(Some(h));
            let start = if select {
                0
            } else {
                GetWindowTextLengthW(h) as usize
            };
            SendMessageW(h, EM_SETSEL, Some(WPARAM(start)), Some(LPARAM(-1)));
            SendMessageW(h, EM_SCROLLCARET, None, None);
        }
    }
    pub fn focus_parent(&self) {
        unsafe {
            let _ = SetFocus(Some(self.parent));
        }
    }
    pub fn restore(&self, id: usize) {
        if self.visible && self.focused().is_none() {
            let id = if self.photos && id == NAME {
                PARENT
            } else {
                id
            };
            unsafe {
                let _ = SetFocus(Some(self.fields[id]));
            }
        }
    }
    pub fn value(&self, i: usize) -> String {
        unsafe {
            let mut buf = vec![0; GetWindowTextLengthW(self.fields[i]) as usize + 1];
            let len = GetWindowTextW(self.fields[i], &mut buf);
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }
    pub fn set(&self, id: usize, text: &str) {
        unsafe {
            let _ = SetWindowTextW(self.fields[id], &HSTRING::from(text));
            if id == PARENT {
                SendMessageW(
                    self.fields[id],
                    EM_SETSEL,
                    Some(WPARAM(text.encode_utf16().count())),
                    Some(LPARAM(-1)),
                );
                SendMessageW(self.fields[id], EM_SCROLLCARET, None, None);
            }
        }
    }
}
impl Drop for Edits {
    fn drop(&mut self) {
        if !self.menu_brush.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.menu_brush.into());
            }
        }
        if !self.font.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.font.into());
            }
        }
    }
}

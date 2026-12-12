use super::*;
use windows::{
    core::{Result, HSTRING},
    Win32::UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_SELECTED, ODT_MENU},
};

impl App {
    fn history_text(&self, id: u32) -> String {
        match id {
            0 => tr("Нет недавних папок").into(),
            1 => {
                if self.photo_origin.as_ref().is_some_and(|p| p.is_absolute()) {
                    tr("Исходная папка").into()
                } else {
                    tr("Исходные папки").into()
                }
            }
            n => self
                .settings
                .recent
                .get(n as usize - 2)
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
        }
    }

    pub(super) fn history_menu(&mut self) -> Result<HMENU> {
        let current = path_from(&self.edits.value(PARENT));
        unsafe {
            let menu = CreatePopupMenu()?;
            if !self.edits.menu_brush.is_invalid() {
                let _ = DeleteObject(self.edits.menu_brush.into());
            }
            self.edits.menu_brush = CreateSolidBrush(rgb(self.colors.surface));
            let info = MENUINFO {
                cbSize: std::mem::size_of::<MENUINFO>() as u32,
                fMask: MIM_BACKGROUND | MIM_STYLE,
                hbrBack: self.edits.menu_brush,
                dwStyle: MNS_NOCHECK,
                ..Default::default()
            };
            let _ = SetMenuInfo(menu, &info);
            let append = |id: u32, path: Option<&std::path::Path>| -> Result<()> {
                let flag = match path {
                    None => MF_GRAYED,
                    Some(p) if same_path(p, &current) => MF_CHECKED,
                    _ => MF_STRING,
                };
                let title = HSTRING::from(self.history_text(id).replace('&', "&&"));
                AppendMenuW(menu, flag, id as usize, &title)?;
                // Preserve the text for keyboard navigation and accessibility.
                let owner = MENUITEMINFOW {
                    cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_FTYPE,
                    fType: MFT_OWNERDRAW,
                    ..Default::default()
                };
                let _ = SetMenuItemInfoW(menu, id, false, &owner);
                Ok(())
            };
            let fill = || -> Result<()> {
                if let Some(origin) = &self.photo_origin {
                    append(1, Some(origin))?;
                }
                for (i, path) in self.settings.recent.iter().enumerate() {
                    if self
                        .photo_origin
                        .as_ref()
                        .is_some_and(|o| same_path(o, path))
                    {
                        continue;
                    }
                    append(i as u32 + 2, Some(path))?;
                }
                if GetMenuItemCount(Some(menu)) == 0 {
                    append(0, None)?;
                }
                Ok(())
            };
            if let Err(e) = fill() {
                let _ = DestroyMenu(menu);
                return Err(e);
            }
            Ok(menu)
        }
    }

    pub(super) fn history_item(&self, m: &WindowMessage) -> bool {
        let px = |n: f32| (self.view.scale * n).round() as i32;
        // WM_MEASUREITEM and WM_DRAWITEM supply these structures for the duration of dispatch.
        unsafe {
            if m.message == WM_MEASUREITEM {
                let d = &mut *(m.lparam.0 as *mut MEASUREITEMSTRUCT);
                if d.CtlType != ODT_MENU {
                    return false;
                }
                d.itemWidth =
                    px(boxes(self.view.size.width, self.edits.photos)[PARENT].width - 20.) as u32;
                d.itemHeight = px(33.) as u32;
            } else {
                let d = &*(m.lparam.0 as *const DRAWITEMSTRUCT);
                if d.CtlType != ODT_MENU {
                    return false;
                }
                let dc = d.hDC;
                let saved = SaveDC(dc);
                let p = self.colors;
                let selected = d.itemState.0 & ODS_SELECTED.0 != 0 && d.itemID != 0;
                let bg = if selected { p.tint } else { p.surface };
                let ink = if selected {
                    p.accent
                } else if d.itemID == 0 {
                    p.muted
                } else {
                    p.ink
                };
                SetDCBrushColor(dc, rgb(bg));
                FillRect(dc, &d.rcItem, HBRUSH(GetStockObject(DC_BRUSH).0));
                SelectObject(dc, self.edits.font.into());
                SetBkMode(dc, TRANSPARENT);
                let mut rect = d.rcItem;
                rect.left += px(9.);
                let flags = DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
                if d.itemState.0 & ODS_CHECKED.0 != 0 {
                    SetTextColor(dc, rgb(p.accent));
                    DrawTextW(dc, &mut [0x2713], &mut rect, flags);
                }
                rect.left += px(23.);
                rect.right -= px(12.);
                SetTextColor(dc, rgb(ink));
                let mut title: Vec<u16> = self.history_text(d.itemID).encode_utf16().collect();
                DrawTextW(dc, &mut title, &mut rect, flags | DT_PATH_ELLIPSIS);
                let _ = RestoreDC(dc, saved);
            }
        }
        true
    }
}

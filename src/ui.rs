use crate::locale::{self, arg, tr, Language, Theme, LANGUAGES, THEMES};
use crate::{edits::*, model::*, shell, worker::*};
use rusterize::{
    native::{Cursor, FileDialog, NativeResponse, RequestId},
    windows::WindowMessage,
    Application, Canvas, Color, Context, Event, Image, Key, PointerPhase, Rect, Size, TextStyle,
    TitleBarStyle, Viewport,
};
use std::{
    path::PathBuf,
    sync::mpsc::{self, TryRecvError},
};
use windows::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

const WIDTH: f32 = 800.;
const HEIGHT_SETTINGS: f32 = 370.;
const PREVIEW_TIMER: usize = 513;
mod history;
mod preferences;
use preferences::{mix, Motion, Palette};
const HEIGHT_FORM: f32 = 424.;
const HEIGHT_HOME: f32 = 292.;
const TIMER: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    Input(usize),
    Recent,
    Browse,
    Slider,
    Primary,
    Cancel,
    Folder,
    Photos,
    Menu,
    Reveal,
    OpenSettings,
    Donate,
    Back,
    Sound,
    PickTheme(Theme),
    PickLang(Language),
}
use Item::*;
#[derive(PartialEq, Eq)]
enum Page {
    Home,
    Form,
    Busy,
    Done,
}

type Picker = mpsc::Receiver<Result<Option<Vec<PathBuf>>, String>>;
pub struct App {
    page: Page,
    prefs: bool,
    pref_error: String,
    return_height: f32,
    motion: Motion,
    colors: Palette,
    preview: Option<crate::preview::Preview>,
    source: Option<Selection>,
    settings: Settings,
    last_parent: PathBuf,
    photo_origin: Option<PathBuf>,
    may_convert: bool,
    restore: usize,
    edits: Edits,
    view: Viewport,
    folder: Image,
    photo: Image,
    over: Option<Item>,
    pressed: Option<Item>,
    key_focus: Option<Item>,
    dialog: Option<RequestId>,
    picker: Option<Picker>,
    registered: bool,
    task: Option<Task>,
    report: Option<Report>,
    error: String,
    save_error: bool,
}

fn rgb(v: Color) -> COLORREF {
    COLORREF(u32::from(v.r) | (u32::from(v.g) << 8) | (u32::from(v.b) << 16))
}
fn path_from(text: &str) -> PathBuf {
    PathBuf::from(text.trim().trim_matches('"'))
}
impl App {
    pub fn new(source: Option<Selection>) -> Self {
        let form = source.is_some();
        let photos = matches!(source, Some(Selection::Photos(_)));
        let height = if photos {
            HEIGHT_FORM - PHOTO_OFFSET
        } else if form {
            HEIGHT_FORM
        } else {
            HEIGHT_HOME
        };
        let kind = if form { Page::Form } else { Page::Home };
        let settings = Settings::read();
        let registered = shell::installed();
        Self {
            registered,
            prefs: false,
            pref_error: String::new(),
            return_height: height,
            motion: Motion::new(settings.ui, registered),
            colors: Palette::new(settings.ui.theme.dark()),
            preview: None,
            page: kind,
            source,
            settings,
            last_parent: PathBuf::new(),
            photo_origin: None,
            may_convert: false,
            restore: NAME,
            edits: Edits::default(),
            view: Viewport::new(WIDTH, height, 1.),
            folder: Image::rgba(
                112,
                112,
                include_bytes!(concat!(env!("OUT_DIR"), "/folder.rgba")).as_slice(),
            )
            .unwrap(),
            photo: Image::rgba(
                112,
                112,
                include_bytes!(concat!(env!("OUT_DIR"), "/photo.rgba")).as_slice(),
            )
            .unwrap(),
            over: None,
            pressed: None,
            key_focus: None,
            dialog: None,
            picker: None,

            task: None,
            report: None,
            error: String::new(),
            save_error: false,
        }
    }
    fn form(&mut self) {
        let Some(src) = self.source.as_ref() else {
            return;
        };
        self.page = Page::Form;
        self.error.clear();
        self.over = None;
        self.key_focus = None;
        self.last_parent = src.default_parent(&self.settings).to_owned();
        self.photo_origin = (!src.folder()).then(|| self.last_parent.clone());
        self.may_convert = matches!(src, Selection::Photos(paths) if paths.iter().any(|p| {
            let ext = p.extension().unwrap_or_default().to_string_lossy();
            !["jpg", "jpeg", "jfif", "jpe", "png"].iter().any(|s| ext.eq_ignore_ascii_case(s))
        }));
        self.edits.photos = !src.folder();
        self.edits.layout(self.view);
        self.restore = if src.folder() { NAME } else { PARENT };
        self.edits.set(PARENT, &self.last_parent.to_string_lossy());
        self.edits.set(NAME, &src.initial(&self.last_parent));
        self.edits
            .set(HEIGHT, &self.settings.options.height.to_string());
        self.edits
            .set(QUALITY, &self.settings.options.quality.to_string());
        self.edits.show(true);
        self.edits.focus(self.restore, false);
        self.preview = crate::preview::Preview::spawn(src.clone());
        if self.preview.is_some() {
            unsafe {
                SetTimer(Some(self.edits.parent), PREVIEW_TIMER, 65, None);
            }
        }
    }
    fn poll_preview(&mut self) {
        if let Some(request) = &self.preview {
            match request.result.try_recv() {
                Ok(bytes) => {
                    if let Ok(image) = Image::rgba(112, 112, bytes) {
                        if self.edits.photos {
                            self.photo = image;
                        } else {
                            self.folder = image;
                        }
                        self.edits.post(REDRAW);
                    }
                }
                Err(TryRecvError::Empty) if !request.expired() => return,
                _ => {}
            }
        }
        self.stop_preview();
    }
    fn stop_preview(&mut self) {
        self.preview = None;
        unsafe {
            let _ = KillTimer(Some(self.edits.parent), PREVIEW_TIMER);
        }
    }
    fn focus_form(&mut self) {
        self.restore = if self.edits.photos { PARENT } else { NAME };
        self.edits.focus(self.restore, false);
    }
    fn choose_parent(&mut self, path: PathBuf) {
        self.edits.set(PARENT, &path.to_string_lossy());
        self.change_dir();
        self.error.clear();
        self.key_focus = None;
        self.focus_form();
    }
    fn replacing(&self) -> bool {
        self.photo_origin
            .as_ref()
            .is_some_and(|p| same_path(p, &path_from(&self.edits.value(PARENT))))
    }
    fn change_dir(&mut self) {
        let parent = path_from(&self.edits.value(PARENT));
        if self.source.as_ref().is_some_and(Selection::folder) && !parent.as_os_str().is_empty() {
            let name = self.edits.value(NAME);
            let updated = rebase(&self.last_parent, &parent, &name);
            if name != updated {
                self.edits.set(NAME, &updated);
            }
            self.last_parent = parent;
        }
    }
    fn settings_from_form(&self) -> Result<Settings, String> {
        let parent = path_from(&self.edits.value(PARENT));
        if (!parent.is_absolute() && !self.replacing())
            || parent.to_string_lossy().contains(['\r', '\n'])
        {
            return Err(tr("Укажите полный путь к папке назначения.").into());
        }
        let options = Options::parse(&self.edits.value(HEIGHT), &self.edits.value(QUALITY))?;
        Ok(Settings {
            parent,
            options,
            ..Settings::default()
        })
    }
    fn save(&mut self) {
        if let (Ok(form), Some(src)) = (self.settings_from_form(), &self.source) {
            let current = Settings::read();
            let mut updated = current.clone();
            let options = if form.options == self.settings.options {
                current.options
            } else {
                form.options
            };
            updated.update(src, &form.parent, options);
            if current != updated {
                self.save_error = updated.save().is_err();
                if !self.save_error {
                    self.settings = updated;
                }
            }
        }
    }
    fn start(&mut self) -> Result<(), String> {
        let name = if self.edits.photos {
            String::new()
        } else {
            valid_name(&self.edits.value(NAME))?.to_owned()
        };
        let dest = self.settings_from_form()?;
        let source = self
            .source
            .clone()
            .ok_or(tr("Выберите папку или фотографии."))?;
        self.stop_preview();
        let task = Task::spawn(Job { source, dest, name })?;
        self.task = Some(task);
        self.page = Page::Busy;
        self.error.clear();
        self.edits.show(false);
        self.begin_timer();
        Ok(())
    }
    fn begin_timer(&self) {
        unsafe {
            SetTimer(Some(self.edits.parent), TIMER, 80, None);
        }
    }
    fn poll(&mut self) {
        if let Some(task) = self.task.as_ref() {
            let result = match task.result.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => return,
                Err(_) => Err(tr("Обработка прервана. Попробуйте ещё раз.").into()),
            };
            self.task = None;
            self.key_focus = None;
            self.over = None;
            self.pressed = None;
            match result {
                Ok(r) => {
                    self.save();
                    if self.settings.ui.sound && r.processed > 0 {
                        shell::play_sound();
                    }
                    self.report = Some(r);
                    self.page = Page::Done;
                }
                Err(e) => {
                    self.page = Page::Form;
                    self.error = e;
                    self.edits.show(true);
                    self.focus_form();
                }
            }
        }
        if let Some(picker) = self.picker.as_ref() {
            let result = match picker.try_recv() {
                Ok(r) => r,
                Err(TryRecvError::Empty) => return,
                Err(_) => Err(tr("Не удалось открыть список файлов.").into()),
            };
            self.picker = None;
            match result {
                Ok(Some(paths)) => {
                    self.source = Some(Selection::Photos(paths));
                    self.form();
                    self.resize_form();
                }
                Err(e) => self.error = e,
                _ => (),
            }
        }
        unsafe {
            let _ = KillTimer(Some(self.edits.parent), TIMER);
        }
    }
    fn resize_form(&self) {
        use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
        unsafe {
            let hwnd = self.edits.parent;
            let dpi = GetDpiForWindow(hwnd).max(96);
            let mut r = RECT {
                right: (WIDTH * dpi as f32 / 96.).round() as i32,
                bottom: ((HEIGHT_FORM - PHOTO_OFFSET) * dpi as f32 / 96.).round() as i32,
                ..Default::default()
            };
            let style = WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32);
            if AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), dpi).is_ok() {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOZORDER,
                );
            }
        }
    }
    fn items(&self) -> Vec<(Item, Rect)> {
        let w = self.view.size.width;
        let mut items = if self.prefs {
            self.preferences_items()
        } else {
            self.page_items()
        };
        if self.page != Page::Busy {
            if !self.prefs {
                items.push((OpenSettings, Rect::new(w - 111., 22., 38., 38.)));
            }
            items.push((Donate, Rect::new(w - 64., 22., 38., 38.)));
        }
        items
    }
    fn page_items(&self) -> Vec<(Item, Rect)> {
        let w = self.view.size.width;
        let y = self.view.size.height - 55.;
        let action = Rect::new(w - 240., y, 214., 38.);
        let cancel = Rect::new(w - 352., y, 102., 38.);
        match self.page {
            Page::Home => vec![
                (Folder, Rect::new(26., 95., (w - 64.) / 2., 86.)),
                (Photos, Rect::new(w / 2. + 6., 95., (w - 64.) / 2., 86.)),
                (Menu, Rect::new(26., 215., w - 52., 54.)),
            ],
            Page::Form => {
                let photos = self.source.as_ref().is_some_and(|s| !s.folder());
                let b = boxes(w, photos);
                let mut path = b[PARENT];
                path.width -= ARROW;
                let mut controls = vec![
                    (Input(PARENT), path),
                    (
                        Recent,
                        Rect::new(path.x + path.width, path.y, ARROW, path.height),
                    ),
                    (Browse, Rect::new(w - 127., 115., 101., 38.)),
                ];
                if !photos {
                    controls.push((Input(NAME), b[NAME]));
                }
                controls.extend([
                    (Input(HEIGHT), b[HEIGHT]),
                    (Slider, Rect::new(208., b[HEIGHT].y, w - 334., 38.)),
                    (Input(QUALITY), b[QUALITY]),
                    (Primary, action),
                    (Cancel, cancel),
                ]);
                controls
            }
            Page::Busy => vec![(Cancel, Rect::new(w - 150., y, 124., 38.))],
            Page::Done => {
                let mut buttons = vec![(Primary, Rect::new(w - 140., y, 114., 38.))];
                if self.report.as_ref().is_some_and(|r| r.path.is_absolute()) {
                    buttons.push((Reveal, Rect::new(w - 320., y, 170., 38.)));
                }
                buttons
            }
        }
    }
    fn rect(&self, item: Item) -> Rect {
        self.items()
            .into_iter()
            .find(|r| r.0 == item)
            .map(|p| p.1)
            .unwrap_or_default()
    }
    fn tab(&mut self, back: bool) {
        let items = self.items();
        let cur = self.edits.focused().map(Input).or(self.key_focus);
        let idx = items.iter().position(|v| Some(v.0) == cur);
        let n = items.len();
        let next = if back {
            (idx.unwrap_or(0) + n - 1) % n
        } else {
            idx.map(|i| (i + 1) % n).unwrap_or(0)
        };
        let item = items[next].0;
        self.key_focus = Some(item);
        if let Input(i) = item {
            self.edits.focus(i, true);
        } else {
            self.edits.focus_parent();
        }
    }
    fn slider(&mut self, x: f32) {
        let r = self.rect(Slider);
        let t = ((x - r.x - 7.) / (r.width - 14.)).clamp(0., 1.);
        self.edits
            .set(QUALITY, &(1 + (99. * t).round() as u32).to_string());
        self.error.clear();
    }
    fn activate(&mut self, item: Item, ctx: &mut Context) {
        if self.dialog.is_some() || self.picker.is_some() {
            return;
        }
        let via_keyboard = self.key_focus == Some(item);
        self.key_focus = None;
        match item {
            OpenSettings | Back => self.toggle_settings(ctx),
            Donate => {
                if !shell::donate(self.edits.parent) {
                    if self.prefs {
                        self.pref_error = tr("Не удалось открыть ссылку.").into();
                    } else {
                        self.error = tr("Не удалось открыть ссылку.").into();
                    }
                }
            }
            Sound | PickTheme(_) | PickLang(_) => {
                self.preference(item, ctx);
                if via_keyboard {
                    self.key_focus = Some(item);
                }
            }
            Recent => self.edits.history(),
            Folder | Browse => {
                let title = if item == Browse {
                    tr("Сохранить в")
                } else {
                    tr("Выберите исходную папку")
                };
                self.dialog = Some(ctx.file_dialog(FileDialog {
                    title: title.into(),
                    directory: true,
                    ..Default::default()
                }));
            }
            Photos => {
                let (s, r) = mpsc::channel();
                let owner = self.edits.parent.0 as usize;
                self.picker = Some(r);
                self.begin_timer();
                std::thread::spawn(move || {
                    let choose = || {
                        let _com = crate::codec::Apartment::start(
                            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                        )?;
                        shell::select_files(HWND(owner as _))
                    };
                    let _ = s.send(choose().map_err(|e| e.to_string()));
                });
            }
            Menu => match shell::register(!self.registered) {
                Ok(_) => {
                    self.registered = !self.registered;
                    self.animate_switches(ctx);
                    if via_keyboard {
                        self.key_focus = Some(Menu);
                    }
                    self.error.clear();
                }
                Err(e) => {
                    let err = format!("{} {e}", tr("Не удалось изменить меню."));
                    if self.prefs {
                        self.pref_error = err;
                    } else {
                        self.error = err;
                    }
                }
            },
            Input(i) => self.edits.focus(i, i >= HEIGHT),
            Slider => (),
            Primary if self.page == Page::Done => ctx.exit(),
            Primary => {
                if let Err(e) = self.start() {
                    self.error = e;
                }
            }
            Cancel => {
                if let Some(t) = self.task.as_ref() {
                    if t.stopping() {
                        ctx.exit();
                    } else {
                        t.cancel();
                    }
                } else {
                    ctx.exit();
                }
            }
            Reveal => {
                if let Some(r) = &self.report {
                    shell::reveal(&r.path);
                }
            }
        }
    }
}

impl Application for App {
    fn window_options(&self) -> rusterize::WindowOptions {
        rusterize::WindowOptions {
            title: "CopynResize".into(),
            size: self.view.size,
            min_size: Size::new(460., 250.),
            title_bar: self.caption(),
            resizable: false,
        }
    }
    fn native_event(&mut self, m: WindowMessage) -> Option<LRESULT> {
        match m.message {
            WM_CREATE => {
                if let Err(e) = self.edits.create(m.hwnd) {
                    self.error = e.to_string();
                    return Some(LRESULT(-1));
                }
            }
            READY => {
                unsafe {
                    let _ = SetForegroundWindow(m.hwnd);
                }
                if self.source.is_some() {
                    self.form();
                }
                unsafe {
                    let _ = InvalidateRect(Some(m.hwnd), None, false);
                }
                return Some(LRESULT(0));
            }
            WM_ACTIVATE if (m.wparam.0 & 65535) == 0 => {
                self.restore = self.edits.focused().unwrap_or(NAME);
            }
            WM_ACTIVATE | WM_SETFOCUS => self.edits.post(RESTORE),
            RESTORE
                if self.page == Page::Form
                    && !self.prefs
                    && self.key_focus.is_none()
                    && self.pressed.is_none()
                    && self.dialog.is_none() =>
            {
                self.edits.restore(self.restore);
                return Some(LRESULT(0));
            }
            REDRAW => {
                unsafe {
                    let _ = InvalidateRect(Some(m.hwnd), None, false);
                }
                return Some(LRESULT(0));
            }
            BUILD_HISTORY if self.page == Page::Form => {
                return Some(LRESULT(self.history_menu().map_or(0, |h| h.0 as isize)));
            }
            PICK_HISTORY if self.page == Page::Form => {
                let path = match m.wparam.0 {
                    0 => None,
                    1 => self.photo_origin.clone(),
                    n => self.settings.recent.get(n - 2).cloned(),
                };
                if let Some(path) = path {
                    self.choose_parent(path);
                } else if unsafe { GetForegroundWindow() } == self.edits.parent {
                    self.edits.restore(self.restore);
                }
                self.over = None;
                self.edits.post(REDRAW);
                return Some(LRESULT(0));
            }
            WM_COMMAND if (m.wparam.0 >> 16) as u32 == EN_CHANGE && self.page == Page::Form => {
                if (m.wparam.0 & 65535) == 101 {
                    self.change_dir();
                }
                self.error.clear();
                self.edits.post(REDRAW);
            }
            WM_MEASUREITEM | WM_DRAWITEM
                if self.page == Page::Form && m.wparam.0 == 0 && m.lparam.0 != 0 =>
            {
                if self.history_item(&m) {
                    return Some(LRESULT(1));
                }
            }
            WM_CTLCOLOREDIT => unsafe {
                let dc = HDC(m.wparam.0 as _);
                let surface = rgb(self.colors.surface);
                SetTextColor(dc, rgb(self.colors.ink));
                SetBkColor(dc, surface);
                SetDCBrushColor(dc, surface);
                return Some(LRESULT(GetStockObject(DC_BRUSH).0 as isize));
            },
            WM_SETTINGCHANGE | WM_THEMECHANGED if self.settings.ui.theme == Theme::System => {
                self.refresh_theme()
            }
            WM_TIMER if m.wparam.0 == PREVIEW_TIMER => {
                self.poll_preview();
                return Some(LRESULT(0));
            }
            WM_TIMER if m.wparam.0 == TIMER => self.poll(),
            WM_CLOSE => {
                if let Some(t) = self.task.as_ref() {
                    t.cancel();
                }
                if self.page == Page::Form {
                    let initial = self.source.as_ref().is_some_and(|s| {
                        same_path(
                            s.default_parent(&self.settings),
                            &path_from(&self.edits.value(PARENT)),
                        )
                    }) && self.edits.value(HEIGHT)
                        == self.settings.options.height.to_string()
                        && self.edits.value(QUALITY) == self.settings.options.quality.to_string();
                    if !initial {
                        self.save();
                    }
                }
            }
            _ => (),
        }
        None
    }
    fn event(&mut self, event: Event, ctx: &mut Context) {
        match event {
            Event::Frame { .. } => ctx.set_animation(self.motion.step()),
            Event::Resize(v) => {
                self.view = v;
                self.edits.layout(v);
            }
            Event::NativeResult { id, result } if Some(id) == self.dialog => {
                self.dialog = None;
                match result {
                    Ok(NativeResponse::Paths(paths)) => {
                        if let Some(path) = paths.into_iter().next() {
                            if self.page == Page::Home {
                                self.source = Some(Selection::Folder(path));
                                self.form();
                                ctx.set_window_size(Size::new(WIDTH, HEIGHT_FORM));
                            } else {
                                self.choose_parent(path);
                            }
                        }
                    }
                    Err(e) => self.error = e.to_string(),
                    _ => {
                        if self.page == Page::Form {
                            self.focus_form();
                        }
                    }
                }
            }
            Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
            } => {
                let current = self.edits.focused().map(Input).or(self.key_focus);
                match key {
                    Key::Tab => self.tab(modifiers.shift),
                    Key::Escape if !repeat => {
                        self.activate(if self.prefs { Back } else { Cancel }, ctx)
                    }
                    Key::Left | Key::Right if self.prefs => {
                        let next = |i: usize, n: usize| {
                            if key == Key::Left {
                                (i + n - 1) % n
                            } else {
                                (i + 1) % n
                            }
                        };
                        let item = match current {
                            Some(PickTheme(t)) => PickTheme(THEMES[next(t as usize, THEMES.len())]),
                            Some(PickLang(l)) => {
                                PickLang(LANGUAGES[next(l as usize, LANGUAGES.len())])
                            }
                            _ => return,
                        };
                        self.key_focus = Some(item);
                        self.activate(item, ctx);
                    }
                    Key::Enter | Key::Space if !repeat => match current {
                        Some(item) if !matches!(item, Input(_) | Slider) => {
                            self.activate(item, ctx)
                        }
                        _ if key == Key::Enter => {
                            let action = if self.prefs {
                                Back
                            } else {
                                match self.page {
                                    Page::Home => Folder,
                                    Page::Busy => return,
                                    _ => Primary,
                                }
                            };
                            self.activate(action, ctx);
                        }
                        _ => (),
                    },
                    Key::Left | Key::Right if current == Some(Slider) => {
                        let q = self.edits.value(QUALITY).parse::<i32>().unwrap_or(82);
                        let q = (q + if key == Key::Left { -1 } else { 1 }).clamp(1, 100);
                        self.edits.set(QUALITY, &q.to_string());
                        self.error.clear();
                    }
                    _ => return,
                }
            }
            Event::Pointer {
                phase,
                position,
                buttons,
                ..
            } => {
                let hit = self
                    .items()
                    .into_iter()
                    .find(|v| v.1.contains(position))
                    .map(|v| v.0);
                if self.over != hit {
                    self.over = hit;
                    let _ = ctx.set_cursor(match hit {
                        Some(Input(_)) => Cursor::Text,
                        Some(_) => Cursor::Hand,
                        None => Cursor::Arrow,
                    });
                } else if phase == PointerPhase::Move && self.pressed != Some(Slider) {
                    return;
                }
                match phase {
                    PointerPhase::Down if buttons & 1 != 0 => {
                        self.key_focus = None;
                        self.pressed = hit;
                        if hit == Some(Slider) {
                            self.slider(position.x);
                        }
                    }
                    PointerPhase::Move if self.pressed == Some(Slider) => self.slider(position.x),
                    PointerPhase::Up => {
                        if let Some(item) = self.pressed.take() {
                            if item == Slider {
                                self.slider(position.x);
                            } else if Some(item) == hit {
                                self.activate(item, ctx);
                            }
                        }
                    }
                    PointerPhase::Cancel => self.pressed = None,
                    _ => (),
                }
            }
            Event::Focus(false) | Event::Suspend => {
                self.over = None;
                self.pressed = None;
            }
            Event::Focus(true) | Event::Resume => (),
            _ => return,
        }
        ctx.request_redraw();
    }
    fn draw(&mut self, c: &mut Canvas<'_>, view: Viewport) {
        self.view = view;
        c.clear(self.colors.base);
        if self.prefs {
            self.draw_settings(c);
            self.top_tools(c);
            return;
        }
        match self.page {
            Page::Home => self.home(c),
            Page::Form => self.draw_form(c),
            Page::Busy => self.busy(c),
            Page::Done => self.done(c),
        }
        if self.page != Page::Busy {
            self.top_tools(c);
        }
    }
}
mod render;

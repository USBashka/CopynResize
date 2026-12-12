use super::*;
use std::time::Instant;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub base: Color,
    pub ink: Color,
    pub muted: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub border: Color,
    pub surface: Color,
    pub danger: Color,
    pub tint: Color,
    pub footer: Color,
    pub separator: Color,
    pub hover: Color,
    pub track: Color,
    pub off: Color,
    pub warning: Color,
    pub caution: Color,
    pub heart: Color,
    pub shadow: Color,
}
impl Palette {
    pub fn new(dark: bool) -> Self {
        let color = |light, night| Color::hex(if dark { night } else { light });
        Self {
            base: color(0xf7f9fa, 0x151d22),
            ink: color(0x172b33, 0xeaf3f6),
            muted: color(0x516671, 0xadc2ca),
            accent: color(0x00766b, 0x51d5bd),
            on_accent: color(0xffffff, 0x082b26),
            border: color(0xc9d4da, 0x40525c),
            surface: color(0xffffff, 0x202c34),
            danger: color(0xb8382e, 0xff988c),
            tint: color(0xe4f4f0, 0x19433f),
            footer: color(0xeff3f5, 0x1b262d),
            separator: color(0xdfe6e9, 0x344751),
            hover: color(0xf3fbfa, 0x263e42),
            track: color(0xd3dee1, 0x41545d),
            off: color(0x85969f, 0x5c737d),
            warning: color(0xffe6b6, 0x533c23),
            caution: color(0x875000, 0xffcd85),
            heart: color(0xd94060, 0xff7c96),
            shadow: color(0xb9c9cf, 0x58707e),
        }
    }
}

pub(super) fn mix(a: Color, b: Color, t: f32) -> Color {
    let ch = |u: u8, v: u8| (u as f32 + (v as f32 - u as f32) * t).round() as u8;
    Color::rgb(ch(a.r, b.r), ch(a.g, b.g), ch(a.b, b.b))
}

pub(super) struct Slide {
    from: f32,
    to: f32,
    start: Instant,
    pub value: f32,
}
impl Slide {
    fn new(pos: f32) -> Self {
        Self {
            from: pos,
            to: pos,
            start: Instant::now(),
            value: pos,
        }
    }
    fn go(&mut self, pos: f32) {
        if pos != self.to {
            self.from = self.value;
            self.to = pos;
            self.start = Instant::now();
        }
    }
    fn step(&mut self, now: Instant) -> bool {
        let t = (now.duration_since(self.start).as_secs_f32() / 0.17).min(1.);
        if t == 1. || self.from == self.to {
            self.value = self.to;
            return false;
        }
        self.value = self.from + (self.to - self.from) * t * t * (3. - 2. * t);
        true
    }
}
pub(super) struct Motion {
    pub menu: Slide,
    pub sound: Slide,
    pub theme: Slide,
    pub lang: Slide,
}
impl Motion {
    pub fn new(p: locale::Preferences, registered: bool) -> Self {
        Self {
            menu: Slide::new(registered as u8 as f32),
            sound: Slide::new(p.sound as u8 as f32),
            theme: Slide::new(p.theme as u8 as f32),
            lang: Slide::new(p.language as u8 as f32),
        }
    }
    pub fn step(&mut self) -> bool {
        let now = Instant::now();
        self.sound.step(now) | self.menu.step(now) | self.theme.step(now) | self.lang.step(now)
    }
}

impl App {
    pub(super) fn animate_switches(&mut self, ctx: &mut Context) {
        let prefs = self.settings.ui;
        self.motion.menu.go(self.registered as u8 as f32);
        self.motion.sound.go(prefs.sound as u8 as f32);
        self.motion.theme.go(prefs.theme as u8 as f32);
        self.motion.lang.go(prefs.language as u8 as f32);
        ctx.set_animation(self.motion.step());
    }
    pub(super) fn preferences_items(&self) -> Vec<(Item, Rect)> {
        let w = self.view.size.width;
        let mut items = vec![(Back, Rect::new(26., 22., 38., 38.))];
        let right = w - 38.;
        let space = (w - 224.).min(520.);
        for (i, &theme) in THEMES.iter().enumerate() {
            let width = (space * 0.81) / 3.;
            items.push((
                PickTheme(theme),
                Rect::new(right - width * (3 - i) as f32, 89., width, 38.),
            ));
        }
        for (i, &lang) in LANGUAGES.iter().enumerate() {
            let width = space / 4.;
            items.push((
                PickLang(lang),
                Rect::new(right - width * (4 - i) as f32, 157., width, 38.),
            ));
        }
        items.push((Sound, Rect::new(26., 215., w - 52., 58.)));
        items.push((Menu, Rect::new(26., 283., w - 52., 58.)));
        items
    }
    pub(super) fn toggle_settings(&mut self, ctx: &mut Context) {
        self.prefs = !self.prefs;
        self.over = None;
        self.key_focus = None;
        self.pressed = None;
        self.pref_error.clear();
        if self.prefs {
            self.restore =
                self.edits
                    .focused()
                    .unwrap_or(if self.edits.photos { PARENT } else { NAME });
            self.edits.show(false);
            self.edits.focus_parent();
            self.return_height = self.view.size.height;
            ctx.set_window_size(Size::new(self.view.size.width, HEIGHT_SETTINGS));
        } else {
            ctx.set_window_size(Size::new(self.view.size.width, self.return_height));
            if self.page == Page::Form {
                self.edits.show(true);
                self.edits.restore(self.restore);
            }
        }
    }
    pub(super) fn refresh_theme(&mut self) {
        self.colors = Palette::new(self.settings.ui.theme.dark());
        let hwnd = self.edits.parent;
        if !hwnd.is_invalid() {
            rusterize::windows::set_title_bar(hwnd, self.caption());
            unsafe {
                let _ = RedrawWindow(Some(hwnd), None, None, RDW_INVALIDATE | RDW_ALLCHILDREN);
            }
        }
    }
    pub(super) fn caption(&self) -> TitleBarStyle {
        TitleBarStyle::colors(self.colors.base, self.colors.ink)
    }
    pub(super) fn preference(&mut self, item: Item, ctx: &mut Context) {
        self.pref_error.clear();
        let was_mixed = self.photo_origin.as_ref().is_some_and(|p| !p.is_absolute());
        let was_replacing = was_mixed && self.replacing();
        match item {
            PickTheme(theme) => {
                self.settings.ui.theme = theme;
                self.refresh_theme();
                ctx.set_title_bar(self.caption());
            }
            PickLang(language) => {
                self.settings.ui.language = language;
                locale::activate(language);
                if was_mixed {
                    let origin = PathBuf::from(tr("Исходные папки"));
                    if was_replacing {
                        self.edits.set(PARENT, &origin.to_string_lossy());
                    }
                    self.photo_origin = Some(origin);
                }
                self.error.clear();
                if let Err(e) = shell::refresh_labels() {
                    self.pref_error = format!("{} {e}", tr("Не удалось изменить меню."));
                }
            }
            Sound => self.settings.ui.sound = !self.settings.ui.sound,
            _ => return,
        }
        let mut current = Settings::read();
        current.ui = self.settings.ui;
        self.save_error = current.save().is_err();
        if self.save_error {
            self.pref_error = tr("Не удалось сохранить настройки.").into();
        }
        self.animate_switches(ctx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn animation_finishes_and_can_reverse() {
        let mut slide = Slide::new(0.);
        slide.go(1.);
        assert!(slide.step(slide.start + Duration::from_millis(85)));
        assert!((slide.value - 0.5).abs() < 0.01);
        slide.go(0.);
        assert!(!slide.step(slide.start + Duration::from_millis(200)));
        assert_eq!(slide.value, 0.);
    }
}

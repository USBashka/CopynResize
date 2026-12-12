use super::*;
use std::f32::consts::TAU;

fn gear(c: &mut Canvas<'_>, x: f32, y: f32, ink: Color, surface: Color) {
    let mut path = rusterize::Path::builder();
    for i in 0..8 {
        for (j, (phase, radius)) in [
            (0., 8.1),
            (0.14, 8.1),
            (0.27, 10.5),
            (0.73, 10.5),
            (0.86, 8.1),
        ]
        .iter()
        .enumerate()
        {
            let angle = (i as f32 + phase - 0.5) * TAU / 8.;
            let pt = (x + radius * angle.cos(), y + radius * angle.sin());
            path = if i == 0 && j == 0 {
                path.move_to(pt)
            } else {
                path.line_to(pt)
            };
        }
    }
    c.fill(path.close().build(), ink);
    c.circle((x, y), 5.8, surface);
    c.circle((x, y), 3.7, ink);
    c.circle((x, y), 2.1, surface);
}
fn heart(c: &mut Canvas<'_>, x: f32, y: f32, color: Color) {
    let pt = |a: f32, b: f32| (x + a, y + b);
    let path = rusterize::Path::builder()
        .move_to(pt(0., 10.))
        .cubic_to(pt(-2.2, 8.), pt(-11.6, 2.1), pt(-11.6, -4.))
        .cubic_to(pt(-11.6, -10.6), pt(-4., -12.), pt(0., -7.5))
        .cubic_to(pt(4., -12.), pt(11.6, -10.6), pt(11.6, -4.))
        .cubic_to(pt(11.6, 2.1), pt(2.2, 8.), pt(0., 10.))
        .close()
        .build();
    c.fill(path, color);
    centered(
        c,
        "$",
        Rect::new(x - 8., y - 9.5, 16., 16.),
        12.5,
        Color::WHITE,
        true,
    );
}
fn flag(c: &mut Canvas<'_>, x: f32, y: f32, lang: Language, ink: Color) {
    let rect = |dx, dy, w, h| Rect::new(x + dx, y + dy, w, h);
    match lang {
        Language::Russian | Language::Argentino => {
            let colors = if lang == Language::Russian {
                [0x181818, 0xffc127, 0xffffff]
            } else {
                [0x6bbaff, 0xffffff, 0x6bbaff]
            };
            for (i, color) in colors.iter().enumerate() {
                c.fill_rect(rect(0., i as f32 * 5., 22., 5.), Color::hex(*color));
            }
            if lang == Language::Argentino {
                c.circle((x + 11., y + 7.5), 1.9, Color::hex(0xe4a323));
            }
        }
        Language::English => {
            let red = Color::hex(0xd52f49);
            c.fill_rect(rect(0., 0., 22., 15.), Color::hex(0x204985));
            for (a, b) in [(0.8, 14.2), (14.2, 0.8)] {
                c.line((x + 0.6, y + a), (x + 21.4, y + b), Color::WHITE, 2.7);
                c.line((x + 0.6, y + a), (x + 21.4, y + b), red, 1.);
            }
            c.fill_rect(rect(8.5, 0., 5., 15.), Color::WHITE);
            c.fill_rect(rect(0., 5., 22., 5.), Color::WHITE);
            c.fill_rect(rect(9.5, 0., 3., 15.), red);
            c.fill_rect(rect(0., 6., 22., 3.), red);
        }
        Language::System => {
            c.circle((x + 11., y + 7.5), 7.2, ink.with_alpha(22));
            for factor in [1., 0.46] {
                let mut line = rusterize::Path::builder();
                for i in 0..=32 {
                    let a = TAU * (i as f32 / 32.);
                    let p = (x + 11. + a.cos() * 7.2 * factor, y + 7.5 + a.sin() * 7.2);
                    line = if i == 0 {
                        line.move_to(p)
                    } else {
                        line.line_to(p)
                    };
                }
                c.stroke(line.close().build(), ink, 1.25);
            }
            c.line((x + 4., y + 7.5), (x + 18., y + 7.5), ink, 1.2);
        }
    }
    if lang != Language::System {
        c.stroke(rect(0., 0., 22., 15.), ink.with_alpha(48), 0.8);
    }
}
fn theme_icon(c: &mut Canvas<'_>, x: f32, y: f32, theme: Theme, ink: Color, bg: Color) {
    match theme {
        Theme::System => {
            c.stroke(Rect::new(x - 8., y - 6.5, 16., 11.), ink, 1.5);
            c.line((x, y + 4.5), (x, y + 7.5), ink, 1.6);
            c.line((x - 5., y + 7.5), (x + 5., y + 7.5), ink, 1.6);
        }
        Theme::Light => {
            c.circle((x, y), 4.8, ink);
            c.circle((x, y), 3.3, bg);
            for k in 0..8 {
                let a = TAU * k as f32 / 8.;
                let pt = |r: f32| (x + r * a.cos(), y + r * a.sin());
                c.line(pt(6.1), pt(8.6), ink, 1.5);
            }
        }
        Theme::Dark => {
            c.circle((x, y), 7.9, ink);
            c.circle((x + 3.6, y - 2.7), 6.6, bg);
        }
    }
}

impl App {
    pub(in crate::ui) fn top_tools(&self, c: &mut Canvas<'_>) {
        let p = self.colors;
        for item in [if self.prefs { Back } else { OpenSettings }, Donate] {
            let area = self.rect(item);
            let hover = self.over == Some(item);
            let down = self.pressed == Some(item) && hover;
            let surface = if down {
                p.tint
            } else if hover {
                p.hover
            } else {
                p.surface
            };
            self.focus_ring(c, item);
            panel(
                c,
                area,
                if hover {
                    if item == Donate {
                        p.heart
                    } else {
                        p.accent
                    }
                } else {
                    p.border
                },
                surface,
                8.,
            );
            let x = area.x + area.width / 2.;
            let y = area.y + area.height / 2. + if down { 1. } else { 0. };
            let ink = if hover { p.accent } else { p.muted };
            match item {
                Donate => heart(c, x, y, p.heart),
                Back => {
                    c.stroke(
                        rusterize::Path::builder()
                            .move_to((x - 1., y - 7.))
                            .line_to((x - 8., y))
                            .line_to((x - 1., y + 7.))
                            .build(),
                        ink,
                        1.9,
                    );
                    c.line((x - 8., y), (x + 8., y), ink, 1.9);
                }
                _ => gear(c, x, y, ink, surface),
            }
        }
    }
    pub(super) fn toggle(&self, c: &mut Canvas<'_>, row: Rect, amount: f32) {
        let x = row.x + row.width - 60.;
        let y = row.y + row.height / 2.;
        c.rounded_rect(
            Rect::new(x, y - 12., 43., 24.),
            12.,
            mix(self.colors.off, self.colors.accent, amount),
        );
        c.circle((x + 12. + 19. * amount, y), 8.3, Color::WHITE);
    }

    fn choices(&self, c: &mut Canvas<'_>, items: &[Item], index: f32) {
        let p = self.colors;
        let first = self.rect(items[0]);
        let track = Rect::new(
            first.x,
            first.y,
            first.width * items.len() as f32,
            first.height,
        );
        c.rounded_rect(track, 8., p.footer);
        let mut slider = first.inset(2.);
        slider.x += first.width * index;
        panel(c, slider, p.accent, p.tint, 6.);
        for &item in items {
            let r = self.rect(item);
            let (label, on) = match item {
                PickTheme(t) => (
                    match t {
                        Theme::System => tr("Системная"),
                        Theme::Light => tr("Светлая"),
                        Theme::Dark => tr("Тёмная"),
                    },
                    self.settings.ui.theme == t,
                ),
                PickLang(l) => (
                    match l {
                        Language::System => tr("Системный"),
                        Language::Russian => "Русский",
                        Language::English => "English",
                        Language::Argentino => "Argentino",
                    },
                    self.settings.ui.language == l,
                ),
                _ => continue,
            };
            let hot = self.over == Some(item) || self.key_focus == Some(item);
            if self.key_focus == Some(item) {
                c.stroke(r.inset(3.), p.accent, 1.);
            }
            let ink = if on || hot { p.accent } else { p.ink };
            let st = font(14., ink, on);
            let offset = if matches!(item, PickTheme(_)) {
                25.
            } else {
                30.
            };
            let x = (r.x + (r.width - width(c, label, &st) - offset) / 2.).round();
            let y = r.y + r.height / 2.;
            match item {
                PickTheme(t) => {
                    theme_icon(c, x + 9., y, t, ink, if on { p.tint } else { p.footer })
                }
                PickLang(l) => flag(c, x, y - 7., l, ink),
                _ => {}
            }
            c.text(label, (x + offset, y + 5.), st);
        }
    }
    pub(in crate::ui) fn draw_settings(&self, c: &mut Canvas<'_>) {
        let p = self.colors;
        let w = self.view.size.width;
        text(c, tr("Настройки"), 78., 50., 24., p.ink, true);
        for (y, label) in [(79., tr("Тема")), (147., tr("Язык"))] {
            panel(c, Rect::new(26., y, w - 52., 58.), p.border, p.surface, 9.);
            text(c, label, 44., y + 34., 15., p.ink, true);
        }
        self.choices(c, &THEMES.map(PickTheme), self.motion.theme.value);
        self.choices(c, &LANGUAGES.map(PickLang), self.motion.lang.value);
        for (item, label, progress) in [
            (Sound, tr("Звук по завершении"), self.motion.sound.value),
            (
                Menu,
                tr("В контекстном меню Проводника"),
                self.motion.menu.value,
            ),
        ] {
            let row = self.rect(item);
            self.focus_ring(c, item);
            panel(
                c,
                row,
                if self.over == Some(item) {
                    p.accent
                } else {
                    p.border
                },
                p.surface,
                9.,
            );
            text(c, label, 44., row.y + 34., 15., p.ink, false);
            self.toggle(c, row, progress);
        }
        if !self.pref_error.is_empty() {
            fit(
                c,
                &self.pref_error,
                (26., 361.),
                w - 52.,
                font(13., p.danger, false),
                false,
            );
        }
    }
}

use super::*;
mod controls;
fn font(size: f32, clr: Color, bold: bool) -> TextStyle {
    let style = TextStyle::new(size, clr).font("Segoe UI");
    if bold {
        style.bold()
    } else {
        style
    }
}
fn width(c: &Canvas<'_>, text: &str, style: &TextStyle) -> f32 {
    c.measure_text(text, style)
        .map(|m| m.width)
        .unwrap_or_default()
}
fn text(c: &mut Canvas<'_>, v: &str, x: f32, y: f32, size: f32, clr: Color, bold: bool) {
    c.text(v, (x, y), font(size, clr, bold));
}
fn folder_icon(c: &mut Canvas<'_>, x: f32, y: f32, clr: Color) {
    let p = |a: f32, b: f32| (x + a, y + b);
    c.stroke(
        rusterize::Path::builder()
            .move_to(p(1., 13.))
            .line_to(p(1., 1.))
            .line_to(p(6., 1.))
            .line_to(p(8., 3.))
            .line_to(p(14., 3.))
            .line_to(p(14., 6.))
            .line_to(p(16., 6.))
            .line_to(p(14., 13.))
            .close()
            .build(),
        clr,
        1.3,
    );
    c.line(p(1., 13.), p(3., 6.), clr, 1.3);
    c.line(p(2.6, 6.), p(14., 6.), clr, 1.3);
}
fn fit(c: &mut Canvas<'_>, v: &str, at: (f32, f32), limit: f32, style: TextStyle, end: bool) {
    if width(c, v, &style) <= limit {
        c.text(v, at, style);
        return;
    }
    let v: Vec<char> = v.chars().collect();
    let evaluate = |n| {
        if end {
            format!("…{}", v[v.len() - n..].iter().collect::<String>())
        } else {
            format!("{}…", v[..n].iter().collect::<String>())
        }
    };
    let (mut lo, mut hi) = (0, v.len());
    while lo + 1 < hi {
        let mid = (lo + hi) / 2;
        if width(c, &evaluate(mid), &style) > limit {
            hi = mid
        } else {
            lo = mid
        }
    }
    c.text(evaluate(lo), at, style);
}
fn centered(c: &mut Canvas<'_>, v: &str, area: Rect, size: f32, clr: Color, bold: bool) {
    let style = font(size, clr, bold);
    let x = area.x + (area.width - width(c, v, &style)) / 2.;
    c.text(
        v,
        (x.round(), (area.y + area.height / 2. + size * 0.35).round()),
        style,
    );
}
fn panel(c: &mut Canvas<'_>, r: Rect, outline: Color, fill: Color, radius: f32) {
    c.rounded_rect(r, radius, outline);
    c.rounded_rect(r.inset(1.), radius - 1., fill);
}
fn bytes(n: u64) -> String {
    if n < 1024 {
        return format!("{n} {}", tr("Б"));
    }
    let (size, unit) = if n < 1_048_576 {
        (1024., tr("КБ"))
    } else {
        (1_048_576., tr("МБ"))
    };
    let rendered = format!("{:.1} {unit}", n as f64 / size);
    if locale::active() == Language::English {
        rendered
    } else {
        rendered.replace('.', ",")
    }
}
impl App {
    fn footer(&self, c: &mut Canvas<'_>) {
        let size = self.view.size;
        let y = size.height - 72.;
        c.fill_rect(Rect::new(0., y, size.width, 72.), self.colors.footer);
        c.fill_rect(Rect::new(0., y, size.width, 1.), self.colors.separator);
    }
    fn focus_ring(&self, c: &mut Canvas<'_>, item: Item) {
        if self.key_focus == Some(item) && self.edits.focused().is_none() {
            c.rounded_rect(self.rect(item).inset(-3.), 9., self.colors.accent);
            c.rounded_rect(self.rect(item).inset(-1.5), 7.5, self.colors.base);
        }
    }
    fn button(&self, c: &mut Canvas<'_>, item: Item, caption: &str, main: bool) {
        let r = self.rect(item);
        let hover = self.over == Some(item);
        let down = hover && self.pressed == Some(item);
        self.focus_ring(c, item);
        if main {
            let fill = if down {
                mix(self.colors.accent, Color::BLACK, 0.20)
            } else if hover {
                mix(self.colors.accent, Color::BLACK, 0.10)
            } else {
                self.colors.accent
            };
            c.rounded_rect(r, 6., fill);
        } else {
            panel(
                c,
                r,
                if hover {
                    self.colors.accent
                } else {
                    self.colors.border
                },
                if down {
                    self.colors.tint
                } else if hover {
                    self.colors.hover
                } else {
                    self.colors.surface
                },
                6.,
            );
        }
        let mut area = r;
        if item == Browse {
            folder_icon(c, r.x + 12., r.y + 12., self.colors.ink);
            area.x += 20.;
            area.width -= 20.;
        }
        centered(
            c,
            caption,
            area,
            14.5,
            if main {
                self.colors.on_accent
            } else {
                self.colors.ink
            },
            main,
        );
    }
    pub(super) fn home(&self, c: &mut Canvas<'_>) {
        let w = self.view.size.width;
        text(
            c,
            tr("Что нужно сжать?"),
            26.,
            50.,
            24.,
            self.colors.ink,
            true,
        );
        for (item, title, art) in [
            (Folder, tr("Папка"), &self.folder),
            (Photos, tr("Фотографии"), &self.photo),
        ] {
            let r = self.rect(item);
            let on = self.over == Some(item);
            self.focus_ring(c, item);
            panel(
                c,
                r,
                if on {
                    self.colors.accent
                } else {
                    self.colors.border
                },
                if self.pressed == Some(item) {
                    self.colors.tint
                } else {
                    self.colors.surface
                },
                10.,
            );
            c.image(art, Rect::new(r.x + 22., r.y + 17., 52., 52.), 1.);
            text(c, title, r.x + 88., r.y + 49., 17., self.colors.ink, true);
        }
        if !self.error.is_empty() {
            fit(
                c,
                &self.error,
                (26., 207.),
                w - 52.,
                font(13., self.colors.danger, false),
                false,
            );
        }
        self.focus_ring(c, Menu);
        let r = self.rect(Menu);
        panel(
            c,
            r,
            if self.over == Some(Menu) {
                self.colors.accent
            } else {
                self.colors.border
            },
            self.colors.surface,
            9.,
        );
        for dy in [21., 27., 33.] {
            c.circle((r.x + 16., r.y + dy), 1.3, self.colors.muted);
            c.line(
                (r.x + 21., r.y + dy),
                (r.x + 33., r.y + dy),
                self.colors.muted,
                1.6,
            );
        }
        text(
            c,
            tr("В контекстном меню Проводника"),
            r.x + 46.,
            r.y + 32.,
            15.,
            self.colors.ink,
            false,
        );
        self.toggle(c, r, self.motion.menu.value);
    }

    pub(super) fn draw_form(&self, c: &mut Canvas<'_>) {
        let w = self.view.size.width;
        let src = self.source.as_ref().unwrap();
        let first = src.first();
        let title = src.title();
        let sub = match src {
            Selection::Photos(v) if v.len() > 1 => {
                v.iter()
                    .take(3)
                    .map(|p| leaf(p))
                    .collect::<Vec<_>>()
                    .join("   ·   ")
                    + if v.len() > 3 { "  …" } else { "" }
            }
            _ => first.parent().unwrap_or(first).display().to_string(),
        };
        c.image(
            if src.folder() {
                &self.folder
            } else {
                &self.photo
            },
            Rect::new(23., 17., 57., 57.),
            1.,
        );
        fit(
            c,
            &title,
            (94., 42.),
            w - 219.,
            font(23., self.colors.ink, true),
            false,
        );
        fit(
            c,
            &sub,
            (95., 65.),
            w - 220.,
            font(13., self.colors.muted, false),
            true,
        );

        let fields = boxes(w, !src.folder());
        let y = fields[HEIGHT].y;
        text(c, tr("Сохранить в"), 26., 105., 14., self.colors.ink, true);
        if src.folder() {
            text(c, tr("Имя папки"), 26., 180., 14., self.colors.ink, true);
        }
        text(c, tr("Высота"), 26., y - 10., 14., self.colors.ink, true);
        text(
            c,
            tr("Качество JPEG"),
            208.,
            y - 10.,
            14.,
            self.colors.ink,
            true,
        );
        let focus = self.edits.focused();
        for (i, r) in fields.into_iter().enumerate() {
            if i == NAME && !src.folder() {
                continue;
            }
            let border = if focus == Some(i) {
                self.colors.accent
            } else if self.over == Some(Input(i)) {
                self.colors.muted
            } else {
                self.colors.border
            };
            panel(c, r, border, self.colors.surface, 6.);
            if focus == Some(i) {
                c.rounded_rect(
                    Rect::new(r.x + 3., r.y + r.height - 2.5, r.width - 6., 2.5),
                    1.25,
                    self.colors.accent,
                );
            }
        }
        let arrow = self.rect(Recent);
        let x = arrow.x + arrow.width / 2.;
        let mid = arrow.y + arrow.height / 2.;
        let highlight = self.over == Some(Recent) || self.key_focus == Some(Recent);
        if highlight {
            c.rounded_rect(arrow.inset(3.), 4., self.colors.tint);
        }
        c.line(
            (arrow.x, mid - 10.),
            (arrow.x, mid + 10.),
            self.colors.border,
            1.,
        );
        let color = if highlight {
            self.colors.accent
        } else {
            self.colors.muted
        };
        c.stroke(
            rusterize::Path::builder()
                .move_to((x - 5., mid - 2.))
                .line_to((x, mid + 3.))
                .line_to((x + 5., mid - 2.))
                .build(),
            color,
            1.8,
        );
        let units = tr("пикс.");
        let unit_style = font(14., self.colors.muted, false);
        let unit_x = fields[HEIGHT].x + fields[HEIGHT].width - 12. - width(c, units, &unit_style);
        c.text(units, (unit_x.round(), y + 24.), unit_style);
        text(c, "%", w - 50., y + 24., 14., self.colors.muted, false);
        self.button(c, Browse, tr("Обзор…"), false);
        let q = self
            .edits
            .value(QUALITY)
            .parse::<u32>()
            .unwrap_or(1)
            .clamp(1, 100);
        let bar = self.rect(Slider);
        self.focus_ring(c, Slider);
        let x = bar.x + 7.;
        let y = bar.y + bar.height / 2.;
        let len = bar.width - 14.;
        let f = (q - 1) as f32 / 99.;
        c.rounded_rect(Rect::new(x, y - 2., len, 4.), 2., self.colors.track);
        if f > 0. {
            c.rounded_rect(Rect::new(x, y - 2., len * f, 4.), 2., self.colors.accent);
        }
        let center = (x + f * len, y);
        c.circle(center, 10., self.colors.shadow);
        c.circle(center, 9., self.colors.surface);
        c.circle(
            center,
            if self.over == Some(Slider) { 7. } else { 5.8 },
            self.colors.accent,
        );
        let replacing = self.replacing();
        let bottom = self.view.size.height - 89.;
        if !self.error.is_empty() {
            let clr = if self.error == STOP {
                self.colors.muted
            } else {
                self.colors.danger
            };
            fit(
                c,
                if self.error == STOP {
                    tr(STOP)
                } else {
                    &self.error
                },
                (26., bottom),
                w - 52.,
                font(13.5, clr, false),
                false,
            );
        } else if src.folder() {
            let name = self.edits.value(NAME);
            let name = name.trim_end();
            let preview = format!("{name}  ›  {}", leaf(first));
            folder_icon(c, 26., bottom - 12., self.colors.muted);
            fit(
                c,
                &preview,
                (50., bottom),
                w - 76.,
                font(13.5, self.colors.muted, false),
                false,
            );
        } else if replacing {
            let caution = self.colors.caution;
            c.circle((34., bottom - 5.), 8., self.colors.warning);
            text(c, "!", 32., bottom - 1., 12., caution, true);
            text(
                c,
                if self.may_convert {
                    tr("Оригиналы будут заменены файлами JPEG или PNG.")
                } else if self.photo_origin.as_ref().is_some_and(|p| !p.is_absolute()) {
                    tr("Каждое фото будет заменено в своей папке.")
                } else {
                    tr("Сжатые фото заменят оригиналы.")
                },
                50.,
                bottom,
                13.5,
                caution,
                false,
            );
        } else {
            folder_icon(c, 26., bottom - 12., self.colors.muted);
            text(
                c,
                tr("Оригиналы останутся без изменений."),
                50.,
                bottom,
                13.5,
                self.colors.muted,
                false,
            );
        }
        self.footer(c);
        self.button(c, Cancel, tr("Отмена"), false);
        self.button(
            c,
            Primary,
            if src.folder() {
                tr("Копировать и сжать")
            } else if replacing {
                tr("Сжать и заменить")
            } else {
                tr("Сжать копии")
            },
            true,
        );
    }

    pub(super) fn busy(&self, c: &mut Canvas<'_>) {
        let w = self.view.size.width;
        let shift = if self.edits.photos { 25. } else { 0. };
        let task = self.task.as_ref().unwrap();
        let p = task
            .control
            .progress
            .try_lock()
            .map(|p| p.clone())
            .unwrap_or_default();
        let caption = if task.stopping() {
            tr("Отмена…")
        } else if p.stage.is_empty() {
            tr("Подготовка…")
        } else {
            p.stage
        };
        let art = if self.source.as_ref().is_some_and(Selection::folder) {
            &self.folder
        } else {
            &self.photo
        };
        c.image(art, Rect::new(28., 49. - shift, 66., 66.), 1.);
        text(c, caption, 31., 160. - shift, 24., self.colors.ink, true);
        fit(
            c,
            &p.file,
            (32., 195. - shift),
            w - 64.,
            font(15., self.colors.muted, false),
            false,
        );
        c.rounded_rect(
            Rect::new(32., 227. - shift, w - 64., 7.),
            3.5,
            Color::hex(0xd6e0e5),
        );
        if p.count > 0 {
            let percent = p.index as f32 / p.count as f32;
            c.rounded_rect(
                Rect::new(32., 227. - shift, ((w - 64.) * percent).max(5.), 7.),
                3.5,
                self.colors.accent,
            );
            text(
                c,
                &format!("{} {} {}", p.index + 1, tr("из"), p.count),
                32.,
                268. - shift,
                14.,
                self.colors.muted,
                false,
            );
        }
        self.footer(c);
        self.button(
            c,
            Cancel,
            if task.stopping() {
                tr("Закрыть")
            } else {
                tr("Отменить")
            },
            false,
        );
    }

    pub(super) fn done(&self, c: &mut Canvas<'_>) {
        let r = self.report.as_ref().unwrap();
        let w = self.view.size.width;
        let photo = self.edits.photos;
        let y = |full, compact| if photo { compact } else { full };
        let warning = r.skipped != 0;
        c.circle(
            (56., y(65., 44.)),
            28.,
            if warning {
                self.colors.warning
            } else {
                self.colors.tint
            },
        );
        if warning {
            text(c, "!", 51., y(75., 54.), 29., self.colors.caution, true);
        } else {
            c.line(
                (44., y(65., 44.)),
                (53., y(74., 53.)),
                self.colors.accent,
                3.8,
            );
            c.line(
                (51., y(74., 53.)),
                (69., y(55., 34.)),
                self.colors.accent,
                3.8,
            );
        }
        text(
            c,
            if warning {
                if r.processed == 0 && r.kept == 0 {
                    tr("Фото не сжаты")
                } else {
                    tr("Часть фото не сжата")
                }
            } else {
                tr("Готово")
            },
            99.,
            y(74., 53.),
            25.,
            self.colors.ink,
            true,
        );
        fit(
            c,
            &if r.path.is_absolute() {
                leaf(&r.path)
            } else {
                tr("Исходные папки").to_owned()
            },
            (29., y(137., 93.)),
            w - 58.,
            font(19., self.colors.ink, true),
            false,
        );
        fit(
            c,
            &if r.path.is_absolute() {
                r.path.display().to_string()
            } else {
                String::new()
            },
            (29., y(161., 115.)),
            w - 58.,
            font(13., self.colors.muted, false),
            true,
        );
        let summary = if r.before == 0 && !warning {
            arg("Скопировано файлов — {}", r.files)
        } else {
            format!(
                "{}     {}",
                arg("Сжато фото — {}", r.processed),
                arg("Без изменений — {}", r.kept + r.skipped)
            )
        };
        text(c, &summary, 29., y(206., 149.), 15., self.colors.ink, false);
        if r.before > 0 {
            let delta = if r.before > r.after {
                format!(
                    "     −{} %",
                    ((1. - r.after as f64 / r.before as f64) * 100.).round() as u32
                )
            } else {
                String::new()
            };
            text(
                c,
                &format!("{}   →   {}{delta}", bytes(r.before), bytes(r.after)),
                29.,
                y(241., 184.),
                21.,
                self.colors.accent,
                true,
            );
        }
        if warning {
            text(
                c,
                &arg(
                    "Пропущено фото — {}. Файлы оставлены без изменений.",
                    r.skipped,
                ),
                29.,
                y(278., 216.),
                14.,
                self.colors.danger,
                false,
            );
            fit(
                c,
                &r.first_issue,
                (29., y(301., 238.)),
                w - 58.,
                font(13., self.colors.muted, false),
                false,
            );
        }
        if r.numbered > 0 {
            text(
                c,
                &arg("Копий с новым именем — {}", r.numbered),
                29.,
                if warning { 324. } else { 278. },
                14.,
                self.colors.muted,
                false,
            );
        }
        if self.save_error {
            text(
                c,
                tr("Не удалось сохранить настройки."),
                if warning && r.numbered > 0 { 268. } else { 29. },
                y(328., 259.),
                13.,
                self.colors.danger,
                false,
            );
        }
        self.footer(c);
        if r.path.is_absolute() {
            self.button(c, Reveal, tr("Открыть папку"), false);
        }
        self.button(c, Primary, tr("Закрыть"), true);
    }
}

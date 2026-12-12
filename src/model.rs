use crate::locale::tr;
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

pub const FORMATS: &[&str] = &[
    "jpg", "jpeg", "jpe", "jfif", "png", "bmp", "tif", "tiff", "webp", "heic", "heif", "avif",
];
pub fn photo(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| FORMATS.iter().any(|f| f.eq_ignore_ascii_case(e)))
}

#[derive(Clone, Debug)]
pub enum Selection {
    Folder(PathBuf),
    Photos(Vec<PathBuf>),
}

impl Selection {
    pub fn first(&self) -> &Path {
        match self {
            Self::Folder(p) => p,
            Self::Photos(p) => &p[0],
        }
    }
    pub fn folder(&self) -> bool {
        matches!(self, Self::Folder(_))
    }
    pub fn origin(&self) -> &Path {
        let parent = self.first().parent().unwrap_or(self.first());
        if let Self::Photos(files) = self {
            if files.iter().skip(1).any(|p| p.parent() != Some(parent)) {
                return Path::new(tr("Исходные папки"));
            }
        }
        parent
    }
    pub fn default_parent<'a>(&'a self, saved: &'a Settings) -> &'a Path {
        if self.folder() && saved.parent.is_absolute() {
            &saved.parent
        } else {
            self.origin()
        }
    }
    pub fn replaces(&self, parent: &Path) -> bool {
        matches!(self, Self::Photos(files) if !files.is_empty()) && same_path(self.origin(), parent)
    }
    pub fn title(&self) -> String {
        match self {
            Self::Photos(v) if v.len() > 1 => {
                let n = v.len();
                match crate::locale::active() {
                    crate::locale::Language::English => return format!("{n} photos"),
                    crate::locale::Language::Argentino => return format!("{n} fotos"),
                    _ => {}
                }
                let form = match (n % 100, n % 10) {
                    (11..=14, _) => "фотографий",
                    (_, 1) => "фотография",
                    (_, 2..=4) => "фотографии",
                    _ => "фотографий",
                };
                format!("{n} {form}")
            }
            _ => leaf(self.first()),
        }
    }
    pub fn initial(&self, parent: &Path) -> String {
        if self.folder() {
            format!("{}{} ", prefix(parent), leaf(self.first()))
        } else {
            String::new()
        }
    }
}
pub fn same_path(a: &Path, b: &Path) -> bool {
    a == b
        || Path::new(&a.to_string_lossy().to_lowercase())
            == Path::new(&b.to_string_lossy().to_lowercase())
}
pub fn leaf(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub fn prefix(dir: &Path) -> String {
    let path = dir.as_os_str().to_string_lossy();
    let name = path
        .trim_end_matches(['\\', '/'])
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .trim();
    if name.to_lowercase().starts_with("ресо") {
        "Ресо ".to_string()
    } else {
        name.chars()
            .next()
            .map(|c| format!("{} ", c.to_uppercase()))
            .unwrap_or_default()
    }
}

pub fn rebase(old: &Path, new: &Path, name: &str) -> String {
    if let Some(rest) = name.strip_prefix(&prefix(old)) {
        format!("{}{rest}", prefix(new))
    } else {
        name.to_string()
    }
}

pub fn valid_name(input: &str) -> Result<&str, String> {
    let name = input.trim_end_matches(' ');
    let part = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let reserved = matches!(
        part.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        part.strip_prefix(p).is_some_and(|s| {
            s.chars().count() == 1
                && s.contains(['1', '2', '3', '4', '5', '6', '7', '8', '9', '¹', '²', '³'])
        })
    });
    if name.is_empty()
        || name.ends_with('.')
        || reserved
        || name.encode_utf16().count() > 255
        || name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c))
    {
        Err(tr("Укажите допустимое имя папки.").into())
    } else {
        Ok(name)
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Options {
    pub height: u32,
    pub quality: u32,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            height: 1080,
            quality: 82,
        }
    }
}
impl Options {
    pub fn parse(h: &str, q: &str) -> Result<Self, String> {
        let height = h
            .parse()
            .ok()
            .filter(|n| (1..=32768).contains(n))
            .ok_or(tr("Высота должна быть от 1 до 32 768 пикселей."))?;
        let quality = q
            .parse()
            .ok()
            .filter(|n| (1..=100).contains(n))
            .ok_or(tr("Качество должно быть от 1 до 100 %."))?;
        Ok(Self { height, quality })
    }
}

const HISTORY_LIMIT: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub ui: crate::locale::Preferences,
    pub parent: PathBuf,
    pub options: Options,
    pub recent: Vec<PathBuf>,
}
impl Settings {
    pub fn remember(&mut self, path: &Path) {
        if !path.is_absolute() || path.to_string_lossy().contains(['\r', '\n']) {
            return;
        }
        self.recent.retain(|p| !same_path(p, path));
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(HISTORY_LIMIT);
    }
    pub fn update(&mut self, src: &Selection, path: &Path, options: Options) {
        self.options = options;
        if src.folder() {
            self.parent = path.to_owned();
        }
        if !src.replaces(path) {
            self.remember(path);
        }
    }
    fn location() -> io::Result<PathBuf> {
        let local = env::var_os("LOCALAPPDATA")
            .ok_or_else(|| io::Error::other(tr("Не найдена папка LocalAppData.")))?;
        Ok(PathBuf::from(local)
            .join("CopynResize")
            .join("settings.txt"))
    }
    fn decode(value: &str) -> Self {
        let mut lines = value.lines();
        let options = Options::parse(
            lines.next().unwrap_or_default(),
            lines.next().unwrap_or_default(),
        )
        .unwrap_or_default();
        let parent = PathBuf::from(lines.next().unwrap_or_default());
        let mut settings = Self {
            ui: Default::default(),
            options,
            parent: if parent.is_absolute() {
                parent
            } else {
                PathBuf::new()
            },
            recent: Vec::new(),
        };
        let mut history = Vec::new();
        for line in lines.take(HISTORY_LIMIT + 1) {
            if let Some(value) = line.strip_prefix("@ui ") {
                settings.ui = crate::locale::Preferences::parse(value);
            } else if history.len() < HISTORY_LIMIT {
                history.push(line);
            }
        }
        for line in history.into_iter().rev() {
            settings.remember(Path::new(line));
        }
        if settings.recent.is_empty() {
            // Version 1.0 stored just one directory.
            settings.remember(&settings.parent.clone());
        }
        settings
    }
    pub fn read() -> Self {
        Self::location()
            .and_then(fs::read_to_string)
            .map(|s| Self::decode(&s))
            .unwrap_or_default()
    }
    pub fn save(&self) -> io::Result<()> {
        self.write(&Self::location()?)
    }
    fn write(&self, file: &Path) -> io::Result<()> {
        fs::create_dir_all(file.parent().unwrap())?;
        let tmp = file.with_extension(format!("{}.tmp", std::process::id()));
        let mut data = format!(
            "{}\n{}\n{}\n",
            self.options.height,
            self.options.quality,
            self.parent.display()
        );
        for path in &self.recent {
            data.push_str(&path.to_string_lossy());
            data.push('\n');
        }
        data.push_str(&self.ui.encode());
        let res = fs::write(&tmp, data).and_then(|_| fs::rename(&tmp, file));
        if res.is_err() {
            let _ = fs::remove_file(tmp);
        }
        res
    }
}
#[derive(Clone)]
pub struct Job {
    pub source: Selection,
    pub dest: Settings,
    pub name: String,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_caret_text() {
        let src = Selection::Folder(PathBuf::from(r"D:\Дело\Съёмка"));
        for (root, want) in [
            (r"D:\Ренессанс", "Р Съёмка "),
            (r"C:\РеСо Гарантия\", "Ресо Съёмка "),
            (r"F:\РЕСО", "Ресо Съёмка "),
            (r"D:\альфа", "А Съёмка "),
            (r"C:\", "C Съёмка "),
        ] {
            assert_eq!(src.initial(Path::new(root)), want);
        }
    }
    #[test]
    fn network_share() {
        assert_eq!(prefix(Path::new(r"\\server\Ресо Гарантия\")), "Ресо ");
        assert_eq!(prefix(Path::new(r"\\server\Файлы\Ренессанс\")), "Р ");
    }
    #[test]
    fn keeps_suffix_and_custom_name() {
        let a = Path::new(r"D:\Район");
        let b = Path::new(r"D:\Ресо Юг");
        assert_eq!(rebase(a, b, "Р Съёмка 14"), "Ресо Съёмка 14");
        assert_eq!(rebase(a, b, "Моё имя"), "Моё имя");
    }
    #[test]
    fn single_component_only() {
        for n in [
            "",
            "  ",
            ".",
            "..",
            "../x",
            r"a\b",
            "x:y",
            "*.png",
            "CON.txt",
            "lpt3",
            "com².jpg",
            "a.",
            "b\0",
        ] {
            assert!(valid_name(n).is_err(), "{n}");
        }
        assert_eq!(valid_name("Р Съёмка ").unwrap(), "Р Съёмка");
    }
    #[test]
    fn persistence() {
        let p = env::temp_dir().join(format!("cnr-config-{}.txt", std::process::id()));
        let mut s = Settings {
            ui: crate::locale::Preferences::parse("dark es-AR on"),
            parent: PathBuf::from(r"C:\Шаблоны\Ресо №1"),
            recent: vec![],
            options: Options {
                height: 900,
                quality: 73,
            },
        };
        s.remember(&s.parent.clone());
        s.remember(Path::new(r"D:\Дела\Ренессанс"));
        s.write(&p).unwrap();
        s.write(&p).unwrap();
        assert_eq!(Settings::decode(&fs::read_to_string(&p).unwrap()), s);
        fs::remove_file(p).unwrap();
        assert_eq!(Settings::decode("77\n401\n..\n"), Settings::default());
        assert_eq!(
            Settings::default().options,
            Options {
                height: 1080,
                quality: 82
            }
        );
    }
    #[test]
    fn old_settings_history_and_photo_default() {
        let mut s = Settings::decode("716\n91\nD:\\Дела\\Ресо\n");
        assert_eq!(s.ui, crate::locale::Preferences::default());
        assert_eq!(s.recent, [s.parent.clone()]);
        let folder = Selection::Folder(PathBuf::from(r"C:\Фото\Съёмка"));
        let pics = Selection::Photos(vec![PathBuf::from(r"C:\Фото\1.jpg")]);
        assert_eq!(pics.default_parent(&s), Path::new(r"C:\Фото"));
        assert!(pics.replaces(Path::new(r"C:\ФОТО\")));
        assert!(!folder.replaces(Path::new(r"C:\Фото")));
        s.update(&pics, pics.origin(), Options::default());
        assert_eq!(s.recent.len(), 1);
        s.update(&pics, Path::new(r"D:\Сжатые"), Options::default());
        assert_eq!(folder.default_parent(&s), Path::new(r"D:\Дела\Ресо"));
        s.remember(Path::new(r"D:\ДЕЛА\Ресо\"));
        assert_eq!(s.recent.len(), 2);
        assert_eq!(s.recent[0], Path::new(r"D:\ДЕЛА\Ресо"));
        assert_eq!(s.recent[1], Path::new(r"D:\Сжатые"));
        for i in 0..15 {
            s.remember(&PathBuf::from(format!(r"D:\Фото {i}")));
        }
        s.remember(Path::new(".."));
        assert_eq!(s.recent.len(), 10);
        assert_eq!(s.recent[0], Path::new(r"D:\Фото 14"));
    }
}

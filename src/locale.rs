use std::sync::atomic::{AtomicU8, Ordering};
use windows::{
    core::w,
    Win32::{Globalization::GetUserDefaultUILanguage, System::Registry::*},
};

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    #[default]
    System,
    Russian,
    English,
    Argentino,
}
pub const THEMES: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];
pub const LANGUAGES: [Language; 4] = [
    Language::System,
    Language::Russian,
    Language::English,
    Language::Argentino,
];

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preferences {
    pub theme: Theme,
    pub language: Language,
    pub sound: bool,
}

impl Preferences {
    pub fn parse(line: &str) -> Self {
        let mut parts = line.split_whitespace();
        let theme = match parts.next() {
            Some("light") => Theme::Light,
            Some("dark") => Theme::Dark,
            _ => Theme::System,
        };
        let language = match parts.next() {
            Some("ru") => Language::Russian,
            Some("en") => Language::English,
            Some("es-AR") => Language::Argentino,
            _ => Language::System,
        };
        Self {
            theme,
            language,
            sound: parts.next() == Some("on"),
        }
    }
    pub fn encode(self) -> String {
        let theme = ["system", "light", "dark"][self.theme as usize];
        let language = ["system", "ru", "en", "es-AR"][self.language as usize];
        let sound = if self.sound { "on" } else { "off" };
        format!("@ui {theme} {language} {sound}\n")
    }
}

impl Theme {
    pub fn dark(self) -> bool {
        if self != Self::System {
            return self == Self::Dark;
        }
        let mut light = 1u32;
        let mut len = 4;
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(std::ptr::from_mut(&mut light).cast()),
                Some(&mut len),
            )
            .is_ok()
                && light == 0
        }
    }
}

fn from_windows(id: u16) -> Language {
    match id & 0x3ff {
        0x19 => Language::Russian,
        0x0a => Language::Argentino,
        _ => Language::English,
    }
}
// CopynResize runs one window per process. Workers use the same locale as the window.
static ACTIVE: AtomicU8 = AtomicU8::new(Language::Russian as u8);
pub fn activate(language: Language) {
    let chosen = match language {
        Language::System => from_windows(unsafe { GetUserDefaultUILanguage() }),
        explicit => explicit,
    };
    ACTIVE.store(chosen as u8, Ordering::Relaxed);
}
pub fn active() -> Language {
    LANGUAGES[ACTIVE.load(Ordering::Relaxed) as usize]
}
pub fn tr(key: &'static str) -> &'static str {
    translate(key, active())
}
pub fn arg(key: &'static str, value: impl std::fmt::Display) -> String {
    tr(key).replacen("{}", &value.to_string(), 1)
}
fn translate(key: &'static str, language: Language) -> &'static str {
    if language == Language::Russian {
        return key;
    }
    let (en, ar) = match key {
        "Настройки" => ("Settings", "Ajustes"),
        "Тема" => ("Theme", "Tema"),
        "Язык" => ("Language", "Idioma"),
        "Системная" => ("System", "Sistema"),
        "Системный" => ("System", "Sistema"),
        "Светлая" => ("Light", "Claro"),
        "Тёмная" => ("Dark", "Oscuro"),
        "Звук по завершении" => {
            ("Play a sound when finished", "Sonido al terminar")
        }
        "Что нужно сжать?" => {
            ("What would you like to compress?", "¿Qué querés comprimir?")
        }
        "Папка" => ("Folder", "Carpeta"),
        "Фотографии" => ("Photos", "Fotos"),
        "В контекстном меню Проводника" => (
            "Show in File Explorer’s context menu",
            "Mostrar en el menú contextual del Explorador",
        ),
        "Сохранить в" => ("Save to", "Guardar en"),
        "Имя папки" => ("Folder name", "Nombre de la carpeta"),
        "Высота" => ("Height", "Alto"),
        "Качество JPEG" => ("JPEG quality", "Calidad JPEG"),
        "пикс." => ("px", "px"),
        "Обзор…" => ("Browse…", "Buscar…"),
        "Оригиналы будут заменены файлами JPEG или PNG." => (
            "JPEG or PNG files will replace the originals.",
            "Los originales se van a reemplazar por archivos JPEG o PNG.",
        ),
        "Каждое фото будет заменено в своей папке." => (
            "Each photo will be replaced in its own folder.",
            "Cada foto se va a reemplazar en su carpeta.",
        ),
        "Сжатые фото заменят оригиналы." => (
            "Compressed photos will replace the originals.",
            "Las fotos comprimidas van a reemplazar a las originales.",
        ),
        "Оригиналы останутся без изменений." => (
            "The originals will stay unchanged.",
            "Los originales se van a conservar.",
        ),
        "Отмена" => ("Cancel", "Cancelar"),
        "Копировать и сжать" => ("Copy and compress", "Copiar y comprimir"),
        "Сжать и заменить" => ("Compress and replace", "Comprimir y reemplazar"),
        "Сжать копии" => ("Compress copies", "Comprimir copias"),
        "Отмена…" => ("Canceling…", "Cancelando…"),
        "Подготовка…" => ("Preparing…", "Preparando…"),
        "Закрыть" => ("Close", "Cerrar"),
        "Отменить" => ("Cancel", "Cancelar"),
        "Фото не сжаты" => ("No photos compressed", "No se comprimieron fotos"),
        "Часть фото не сжата" => {
            ("Some photos were skipped", "Se omitieron algunas fotos")
        }
        "Готово" => ("Done", "Listo"),
        "Исходные папки" => ("Original folders", "Carpetas de origen"),
        "Исходная папка" => ("Original folder", "Carpeta de origen"),
        "Нет недавних папок" => ("No recent folders", "No hay carpetas recientes"),
        "Открыть папку" => ("Open folder", "Abrir carpeta"),
        "Не удалось сохранить настройки." => (
            "Couldn’t save settings.",
            "No se pudieron guardar los ajustes.",
        ),
        "Не удалось открыть ссылку." => {
            ("Couldn’t open the link.", "No se pudo abrir el enlace.")
        }
        "Выберите исходную папку" => {
            ("Select the source folder", "Elegí la carpeta de origen")
        }
        "Выберите фотографии" => ("Select photos", "Elegí las fotos"),
        "Выберите только фотографии." => {
            ("Select photos only.", "Seleccioná solo fotos.")
        }
        "Сжать в CopynResize" => ("Compress with CopynResize", "Comprimir con CopynResize"),
        "Копировать и сжать в CopynResize" => (
            "Copy and compress with CopynResize",
            "Copiar y comprimir con CopynResize",
        ),
        "Выберите одну папку или несколько фотографий." => (
            "Select one folder or one or more photos.",
            "Elegí una carpeta o una o varias fotos.",
        ),
        "Выберите папку или фотографии." => {
            ("Select a folder or photos.", "Elegí una carpeta o fotos.")
        }
        "Укажите полный путь к папке назначения." => (
            "Enter the full destination path.",
            "Ingresá la ruta completa de la carpeta de destino.",
        ),
        "Обработка прервана. Попробуйте ещё раз." => (
            "Processing was interrupted. Try again.",
            "Se interrumpió el proceso. Probá de nuevo.",
        ),
        "Не удалось открыть список файлов." => (
            "Couldn’t open the file list.",
            "No se pudo abrir la lista de archivos.",
        ),
        "Не удалось изменить меню." => (
            "Couldn’t update the context menu.",
            "No se pudo modificar el menú contextual.",
        ),
        "Укажите допустимое имя папки." => (
            "Enter a valid folder name.",
            "Ingresá un nombre de carpeta válido.",
        ),
        "Высота должна быть от 1 до 32 768 пикселей." => (
            "Height must be between 1 and 32,768 pixels.",
            "El alto debe estar entre 1 y 32.768 píxeles.",
        ),
        "Качество должно быть от 1 до 100 %." => (
            "Quality must be between 1 and 100%.",
            "La calidad debe estar entre el 1 y el 100 %.",
        ),
        "Не найдена папка LocalAppData." => (
            "LocalAppData folder not found.",
            "No se encontró la carpeta LocalAppData.",
        ),
        "Подсчёт файлов" => ("Counting files", "Contando archivos"),
        "Проверка папки" => ("Checking folder", "Revisando la carpeta"),
        "Проверка фотографий" => ("Checking photos", "Revisando las fotos"),
        "Копирование" => ("Copying", "Copiando"),
        "Сжатие фотографий" => ("Compressing photos", "Comprimiendo fotos"),
        "Обработка остановлена. Готовые файлы сохранены." => {
            (
                "Stopped. Completed files were saved.",
                "Se detuvo el proceso. Se guardaron los archivos terminados.",
            )
        }
        "Слишком много блоков PNG." => {
            ("Too many PNG chunks.", "Demasiados bloques PNG.")
        }
        "Многостраничное изображение" => {
            ("Multi-page image", "Imagen de varias páginas")
        }
        "Анимированное изображение" => ("Animated image", "Imagen animada"),
        "Неизвестный формат" => ("Unknown format", "Formato desconocido"),
        "Недопустимый размер изображения" => (
            "Invalid image dimensions",
            "Dimensiones de imagen no válidas",
        ),
        "Файл оказался ссылкой." => {
            ("The file is a link.", "El archivo es un enlace.")
        }
        "Слишком много одинаковых имён." => (
            "Too many files with the same name.",
            "Hay demasiados archivos con el mismo nombre.",
        ),
        "Выберите исходную папку." => {
            ("Select a source folder.", "Elegí una carpeta de origen.")
        }
        "Выберите место за пределами исходной папки." => (
            "Choose a location outside the source folder.",
            "Elegí un destino fuera de la carpeta de origen.",
        ),
        "Выберите фотографии." => ("Select photos.", "Elegí las fotos."),
        "Укажите папку назначения." => (
            "Choose a destination folder.",
            "Elegí una carpeta de destino.",
        ),
        "Не удалось открыть папку назначения." => (
            "Couldn’t open the destination folder.",
            "No se pudo abrir la carpeta de destino.",
        ),
        "Не удалось запустить обработку фото." => (
            "Couldn’t start processing photos.",
            "No se pudo iniciar el procesamiento de las fotos.",
        ),
        "Нельзя копировать исходную папку саму в себя." => (
            "A folder can’t be copied into itself.",
            "No se puede copiar una carpeta dentro de sí misma.",
        ),
        "«{}» — ссылка или точка подключения. Копирование остановлено." => {
            (
                "“{}” is a link or mount point. Copying stopped.",
                "“{}” es un enlace o punto de montaje. Se detuvo la copia.",
            )
        }
        "«{}» не является файлом." => {
            ("“{}” isn’t a file.", "“{}” no es un archivo.")
        }
        "«{}» изменён после копирования." => (
            "“{}” changed after copying.",
            "“{}” cambió después de la copia.",
        ),
        "Ошибка записи «{}». Скопируйте файл заново." => (
            "Couldn’t write “{}”. Copy the file again.",
            "No se pudo guardar “{}”. Volvé a copiar el archivo.",
        ),
        "Нельзя скопировать «{}»." => {
            ("Can’t copy “{}”.", "No se puede copiar “{}”.")
        }
        "В выборе повторяется имя «{}»." => (
            "The selection contains several files named “{}”.",
            "Hay varios archivos llamados “{}” en la selección.",
        ),
        "Неизвестный тип файла «{}»." => (
            "Unsupported file type for “{}”.",
            "Tipo de archivo no compatible para “{}”.",
        ),
        "В папке уже есть «{}». Выберите другую папку." => (
            "“{}” already exists. Choose another folder.",
            "Ya existe “{}”. Elegí otra carpeta.",
        ),
        "«{}» — ссылка. Выберите обычную папку." => (
            "“{}” is a link. Choose a regular folder.",
            "“{}” es un enlace. Elegí una carpeta normal.",
        ),
        "Имя «{}» занято файлом. Укажите другое имя папки." => {
            (
                "A file named “{}” already exists. Choose another folder name.",
                "Ya existe un archivo llamado “{}”. Elegí otro nombre para la carpeta.",
            )
        }
        "Слишком много копий «{}»." => {
            ("Too many copies of “{}”.", "Hay demasiadas copias de “{}”.")
        }
        "Выберите файл фотографии «{}»." => (
            "Select a photo file for “{}”.",
            "Elegí un archivo de foto para “{}”.",
        ),
        "Повторно выбрано фото «{}»." => (
            "“{}” was selected twice.",
            "Seleccionaste la foto “{}” dos veces.",
        ),
        "Файл «{}» был изменён. Выберите его заново." => (
            "“{}” changed. Select it again.",
            "“{}” cambió. Volvé a seleccionarlo.",
        ),
        "«{}» доступен только для чтения." => {
            ("“{}” is read-only.", "“{}” es de solo lectura.")
        }
        "Скопировано файлов — {}" => {
            ("Files copied — {}", "Archivos copiados — {}")
        }
        "Сжато фото — {}" => ("Photos compressed — {}", "Fotos comprimidas — {}"),
        "Без изменений — {}" => ("Unchanged — {}", "Sin cambios — {}"),
        "Пропущено фото — {}. Файлы оставлены без изменений." => {
            (
                "Photos skipped — {}. Files were left unchanged.",
                "Fotos omitidas — {}. Los archivos quedaron sin cambios.",
            )
        }
        "Копий с новым именем — {}" => {
            ("Copies renamed — {}", "Copias con otro nombre — {}")
        }
        "из" => ("of", "de"),
        "Б" => ("B", "B"),
        "КБ" => ("KB", "KB"),
        "МБ" => ("MB", "MB"),
        _ => return key,
    };
    if language == Language::Argentino {
        ar
    } else {
        en
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_languages() {
        assert_eq!(from_windows(0x0419), Language::Russian);
        assert_eq!(from_windows(0x0409), Language::English);
        assert_eq!(from_windows(0x2c0a), Language::Argentino);
        assert_eq!(from_windows(0x0407), Language::English);
        assert_eq!(
            translate("Что нужно сжать?", Language::Argentino),
            "¿Qué querés comprimir?"
        );
        assert_eq!(
            translate("Сжать и заменить", Language::English),
            "Compress and replace"
        );
    }
}

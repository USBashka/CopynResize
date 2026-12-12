use crate::locale::{arg, tr};
use crate::{codec::Imaging, model::*};
use std::{
    fs::{self, File},
    io::{self, Read, Seek, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex,
    },
    time::Duration,
};
use windows::Win32::{
    Foundation::HANDLE,
    Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_OPEN_REPARSE_POINT,
    },
};

pub type Outcome = Result<Report, String>;
mod merge;
mod original;
pub const STOP: &str = "Обработка остановлена. Готовые файлы сохранены.";
#[derive(Default, Clone)]
pub struct Progress {
    pub stage: &'static str,
    pub file: String,
    pub index: usize,
    pub count: usize,
}
#[derive(Default, Debug)]
pub struct Report {
    pub path: PathBuf,
    pub processed: usize,
    pub kept: usize,
    pub skipped: usize,
    pub first_issue: String,
    pub before: u64,
    pub after: u64,
    pub files: usize,
    pub numbered: usize,
}
impl Report {
    fn skip(&mut self, message: String) {
        self.skipped += 1;
        if self.first_issue.is_empty() {
            self.first_issue = message;
        }
    }
}

#[derive(Default)]
pub struct Control {
    pub progress: Mutex<Progress>,
    pub stop: AtomicBool,
}
impl Control {
    fn check(&self) -> Result<(), String> {
        if self.stop.load(Ordering::Acquire) {
            Err(STOP.into())
        } else {
            Ok(())
        }
    }
    fn update(
        &self,
        stage: &'static str,
        p: &Path,
        index: usize,
        count: usize,
    ) -> Result<(), String> {
        self.check()?;
        if let Ok(mut state) = self.progress.lock() {
            *state = Progress {
                stage,
                file: leaf(p),
                index,
                count,
            };
        }
        Ok(())
    }
}

pub struct Task {
    pub control: Arc<Control>,
    pub result: mpsc::Receiver<Outcome>,
}
impl Task {
    pub fn spawn(job: Job) -> Result<Self, String> {
        let control = Arc::new(Control::default());
        let (sender, result) = mpsc::channel();
        let other = control.clone();
        std::thread::Builder::new()
            .name("CopynResize".into())
            .spawn(move || {
                let _ = sender.send(process(&job, &other));
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { control, result })
    }
    pub fn cancel(&self) {
        self.control.stop.store(true, Ordering::Release);
    }
    pub fn stopping(&self) -> bool {
        self.control.stop.load(Ordering::Acquire)
    }
}
impl Drop for Task {
    fn drop(&mut self) {
        self.cancel();
        // The native window has already closed. Never wait indefinitely for a network drive or codec.
        let _ = self.result.recv_timeout(Duration::from_secs(2));
    }
}

fn describe(p: &Path, e: io::Error) -> String {
    format!("«{}» — {e}", leaf(p))
}
fn plain(p: &Path) -> Result<fs::Metadata, String> {
    let m = fs::symlink_metadata(p).map_err(|e| describe(p, e))?;
    if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(arg(
            "«{}» — ссылка или точка подключения. Копирование остановлено.",
            leaf(p),
        ));
    }
    Ok(m)
}

fn within(source: &Path, dest: &Path) -> bool {
    let src = source.to_string_lossy().to_uppercase();
    let dst = dest.to_string_lossy().to_uppercase();
    dst == src || dst.starts_with(&(src + r"\"))
}

fn create_file(path: &Path) -> io::Result<File> {
    File::options()
        .create_new(true)
        .write(true)
        .share_mode(1)
        .open(path)
}

fn write_new<T>(
    path: &Path,
    write: impl FnOnce(&mut File) -> Result<T, String>,
) -> Result<T, String> {
    let file = create_file(path).map_err(|e| describe(path, e))?;
    write_created(path, file, write)
}

// Only files exclusively created by this job may be removed on cancellation.
fn write_created<T>(
    path: &Path,
    mut file: File,
    write: impl FnOnce(&mut File) -> Result<T, String>,
) -> Result<T, String> {
    let result = write(&mut file);
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FileId(u32, u32, u32);
fn identity(file: &File) -> io::Result<FileId> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe {
        GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info)?;
    }
    if info.nNumberOfLinks > 1 || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
        return Err(io::Error::other(tr("Файл оказался ссылкой.")));
    }
    Ok(FileId(
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

enum Target<'a> {
    Copy { from: &'a Path },
    Original { modified: u64 },
}
struct Photo<'a> {
    target: Target<'a>,
    path: PathBuf,
    size: u64,
    id: FileId,
}

fn copy_file(
    from: &Path,
    intended: &Path,
    buffer: &mut [u8],
    control: &Control,
    reserved: Option<&merge::Reserved>,
) -> Result<(PathBuf, u64, Option<FileId>), String> {
    if !plain(from)?.is_file() {
        return Err(arg("«{}» не является файлом.", leaf(from)));
    }
    let mut input = File::open(from).map_err(|e| describe(from, e))?;
    let (to, file) = merge::create_copy(intended, reserved, control)?;
    let (size, id) = write_created(&to, file, |output| {
        let mut size = 0;
        loop {
            control.check()?;
            let n = input.read(buffer).map_err(|e| describe(from, e))?;
            if n == 0 {
                break;
            }
            output
                .write_all(&buffer[..n])
                .map_err(|e| describe(&to, e))?;
            size += n as u64;
        }
        if let Ok(time) = input.metadata().and_then(|m| m.modified()) {
            let _ = output.set_modified(time);
        }
        let id = if photo(&to) {
            Some(identity(output).map_err(|e| describe(&to, e))?)
        } else {
            None
        };
        Ok((size, id))
    })?;
    Ok((to, size, id))
}

impl Photo<'_> {
    fn write_copy(&self, from: &Path, encoded: &crate::codec::Encoded) -> Result<(), String> {
        let path = &self.path;
        // Never follow a replacement link or modify an unrelated file introduced during the job.
        let open = || {
            File::options()
                .write(true)
                .share_mode(0)
                .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
                .open(path)
        };
        let mut opened = open();
        // Explorer can briefly hold a new photo while reading its thumbnail.
        for ms in [25, 50, 100, 200] {
            if !matches!(&opened, Err(e) if e.raw_os_error()==Some(32)) {
                break;
            }
            std::thread::sleep(Duration::from_millis(ms));
            opened = open();
        }
        let mut file = opened.map_err(|e| describe(path, e))?;
        if identity(&file).map_err(|e| describe(path, e))? != self.id
            || file.metadata().map_err(|e| describe(path, e))?.len() != self.size
        {
            return Err(arg("«{}» изменён после копирования.", leaf(path)));
        }
        if let Some(ext) = encoded.ext {
            let target = converted_path(path, ext)?;
            write_new(&target, |f| {
                f.write_all(&encoded.data).map_err(|e| describe(&target, e))
            })?;
            drop(file);
            return fs::remove_file(path).map_err(|e| describe(path, e));
        }
        // No cancellation point between writing a complete image and setting the new length.
        let result = file
            .write_all(&encoded.data)
            .and_then(|_| file.set_len(encoded.data.len() as u64));
        if let Err(e) = result {
            let mut restore = || -> io::Result<()> {
                let mut src = File::open(from)?;
                file.rewind()?;
                let count = io::copy(&mut src, &mut file)?;
                file.set_len(count)
            };
            if let Err(restore_error) = restore() {
                return Err(format!(
                    "{} {restore_error}",
                    arg("Ошибка записи «{}». Скопируйте файл заново.", leaf(path))
                ));
            }
            return Err(describe(path, e));
        }
        Ok(())
    }
}

fn converted_path(path: &Path, ext: &str) -> Result<PathBuf, String> {
    let target = path.with_extension(ext);
    if !target.try_exists().map_err(|e| describe(&target, e))? {
        return Ok(target);
    }
    for n in 2..10002 {
        let numbered = merge::numbered_path(&target, n);
        if !numbered.try_exists().map_err(|e| describe(&numbered, e))? {
            return Ok(numbered);
        }
    }
    Err(tr("Слишком много одинаковых имён.").into())
}

type CopyPlan = (Vec<PathBuf>, Vec<(PathBuf, PathBuf)>);
fn plan(source: &Selection, base: &Path, control: &Control) -> Result<CopyPlan, String> {
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    match source {
        Selection::Folder(p) => {
            if !plain(p)?.is_dir() || p.file_name().is_none() {
                return Err(tr("Выберите исходную папку.").into());
            }
            let full = fs::canonicalize(p).map_err(|e| describe(p, e))?;
            if within(&full, base) {
                return Err(tr("Выберите место за пределами исходной папки.").into());
            }
            let mut queue = vec![(full, PathBuf::from(p.file_name().unwrap()))];
            while let Some((src, rel)) = queue.pop() {
                control.update(tr("Подсчёт файлов"), &src, files.len(), 0)?;
                dirs.push(rel.clone());
                for entry in fs::read_dir(&src).map_err(|e| describe(&src, e))? {
                    control.check()?;
                    let entry = entry.map_err(|e| describe(&src, e))?;
                    let path = entry.path();
                    let m = plain(&path)?;
                    let next = rel.join(entry.file_name());
                    if m.is_dir() {
                        queue.push((path, next));
                    } else if m.is_file() {
                        files.push((path, next));
                    } else {
                        return Err(arg("Нельзя скопировать «{}».", leaf(&path)));
                    }
                }
            }
        }
        Selection::Photos(paths) => {
            if paths.is_empty() {
                return Err(tr("Выберите фотографии.").into());
            }
            let mut names = std::collections::HashSet::new();
            for p in paths {
                control.check()?;
                if !names.insert(leaf(p).to_uppercase()) {
                    return Err(arg("В выборе повторяется имя «{}».", leaf(p)));
                }
                if !photo(p) || !plain(p)?.is_file() {
                    return Err(arg("Неизвестный тип файла «{}».", leaf(p)));
                }
                files.push((p.clone(), PathBuf::from(p.file_name().unwrap())));
            }
        }
    }
    Ok((dirs, files))
}

pub fn process(job: &Job, control: &Control) -> Outcome {
    run(job, control, || {})
}

fn run(job: &Job, control: &Control, after_copy: impl FnOnce()) -> Outcome {
    let parent = &job.dest.parent;
    control.update(tr("Проверка папки"), parent, 0, 0)?;
    if job.source.replaces(parent) {
        let Selection::Photos(paths) = &job.source else {
            unreachable!()
        };
        let photos = original::prepare(paths, control)?;
        let report = Report {
            path: job.source.origin().to_owned(),
            files: photos.len(),
            ..Report::default()
        };
        after_copy();
        return compress(photos, job.dest.options, control, report);
    }
    if !parent.is_absolute() {
        return Err(tr("Укажите полный путь к папке назначения.").into());
    }
    let base = fs::canonicalize(parent)
        .map_err(|e| format!("{} {e}", tr("Не удалось открыть папку назначения.")))?;
    if !base.is_dir() {
        return Err(tr("Укажите папку назначения.").into());
    }
    let (dirs, files) = plan(&job.source, &base, control)?;
    control.check()?;
    let (dest, display, reserved) = if let Selection::Folder(source) = &job.source {
        let name = valid_name(&job.name)?;
        let dest = base.join(name);
        let merging = merge::directories(source, &dest, &dirs, control)?;
        let reserved = merging.then(|| merge::reserve_names(&dest, &files));
        (dest, parent.join(name), reserved)
    } else {
        for (_, rel) in &files {
            control.check()?;
            if base.join(rel).try_exists().map_err(|e| describe(rel, e))? {
                return Err(arg(
                    "В папке уже есть «{}». Выберите другую папку.",
                    leaf(rel),
                ));
            }
        }
        (base, parent.clone(), None)
    };
    let mut buffer = vec![0; 256 * 1024];
    let mut report = Report {
        path: display,
        files: files.len(),
        ..Report::default()
    };
    let mut photos = Vec::new();
    for (i, (path, rel)) in files.iter().enumerate() {
        control.update(tr("Копирование"), path, i, files.len())?;
        let intended = dest.join(rel);
        let (output, size, id) =
            copy_file(path, &intended, &mut buffer, control, reserved.as_ref())?;
        if output != intended {
            report.numbered += 1;
        }
        if let Some(id) = id {
            photos.push(Photo {
                target: Target::Copy { from: path },
                path: output,
                size,
                id,
            });
        }
    }

    // Only the completed destination copies are passed to the encoder.
    after_copy();
    compress(photos, job.dest.options, control, report)
}

fn compress(
    photos: Vec<Photo<'_>>,
    options: Options,
    control: &Control,
    mut report: Report,
) -> Outcome {
    control.check()?;
    if photos.is_empty() {
        return Ok(report);
    }
    let codec = Imaging::new()
        .map_err(|e| format!("{} {e}", tr("Не удалось запустить обработку фото.")))?;
    for (i, photo) in photos.iter().enumerate() {
        let path = &photo.path;
        control.update(tr("Сжатие фотографий"), path, i, photos.len())?;
        report.before += photo.size;
        report.after += photo.size;
        let lock = match photo.target {
            Target::Original { modified } => match photo.lock_original(modified, false) {
                Ok(f) => Some(f),
                Err(e) => {
                    report.skip(e);
                    continue;
                }
            },
            Target::Copy { .. } => None,
        };
        let info = match codec.encode(path, options) {
            Ok(info) => info,
            Err(e) => {
                report.skip(format!("{} — {}", leaf(path), e.message()));
                continue;
            }
        };
        control.check()?;
        let new_size = info.data.len() as u64;
        if !info.resized && new_size >= photo.size {
            report.kept += 1;
            continue;
        }
        match photo.target {
            Target::Original { modified } => {
                if let Err(e) = photo.replace(modified, lock.unwrap(), &info, control) {
                    if e == STOP {
                        return Err(e);
                    }
                    report.skip(e);
                    continue;
                }
            }
            Target::Copy { from } => photo.write_copy(from, &info)?,
        }
        report.after = report.after - photo.size + new_size;
        report.processed += 1;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_selection_cannot_overwrite_a_different_file() {
        let dir = std::env::temp_dir().join(format!("cnr-changed-{:?}", unsafe {
            windows::Win32::System::Com::CoCreateGuid().unwrap()
        }));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("Выбор.jpg");
        fs::copy("fixtures/details.jpg", &path).unwrap();
        let job = Job {
            source: Selection::Photos(vec![path.clone()]),
            dest: Settings {
                parent: dir.clone(),
                ..Default::default()
            },
            name: String::new(),
        };
        let r = run(&job, &Control::default(), || {
            fs::rename(&path, dir.join("старое.jpg")).unwrap();
            fs::copy("fixtures/details.jpg", &path).unwrap();
        })
        .unwrap();
        assert_eq!((r.processed, r.skipped), (0, 1));
        assert!(r.first_issue.contains("изменён"));
        assert_eq!(
            fs::read(&path).unwrap(),
            fs::read("fixtures/details.jpg").unwrap()
        );
        fs::hard_link(&path, dir.join("ссылка.jpg")).unwrap();
        assert!(process(&job, &Control::default()).is_err());
        assert_eq!(
            fs::read(&path).unwrap(),
            fs::read("fixtures/details.jpg").unwrap()
        );
        fs::remove_dir_all(&dir).unwrap();
    }
    #[test]
    fn direct_copy_precedes_compression() {
        let dir = std::env::temp_dir().join(format!("cnr-two-phase-{:?}", unsafe {
            windows::Win32::System::Com::CoCreateGuid().unwrap()
        }));
        fs::create_dir(&dir).unwrap();
        let src = dir.join("Съёмка");
        let dest = dir.join("Ресо");
        fs::create_dir(&src).unwrap();
        fs::create_dir(&dest).unwrap();
        let job = Job {
            source: Selection::Folder(src.clone()),
            dest: Settings {
                parent: dest.clone(),
                ui: Default::default(),
                recent: Vec::new(),
                options: Options {
                    height: 120,
                    quality: 82,
                },
            },
            name: "Ресо Съёмка 24".into(),
        };
        for n in ["один.jpg", "два.jpg", "три.jpg"] {
            fs::copy("fixtures/details.jpg", src.join(n)).unwrap();
        }
        fs::write(src.join("документ.txt"), b"abc").unwrap();
        let visible = dest.join(&job.name).join("Съёмка");
        let check = || {
            assert_eq!(fs::read_dir(&dest).unwrap().count(), 1);
            assert_eq!(fs::read_dir(&visible).unwrap().count(), 4);
            for f in fs::read_dir(&src).unwrap() {
                let f = f.unwrap();
                assert_eq!(
                    fs::read(f.path()).unwrap(),
                    fs::read(visible.join(f.file_name())).unwrap()
                );
            }
        };
        let ctl = Control::default();
        let result = run(&job, &ctl, || {
            check();
            ctl.stop.store(true, Ordering::Release);
        });
        assert_eq!(result.unwrap_err(), STOP);
        check();
        let mut next = job.clone();
        next.name.push('а');
        let another = dest.join(&next.name).join("Съёмка/один.jpg");
        let mut id = None;
        let r = run(&next, &Control::default(), || {
            id = Some(identity(&File::open(&another).unwrap()).unwrap());
            assert_eq!(
                fs::read(&another).unwrap(),
                fs::read(src.join("один.jpg")).unwrap()
            );
        })
        .unwrap();
        assert_eq!(r.processed, 3);
        assert!(identity(&File::open(&another).unwrap()).unwrap() == id.unwrap());
        assert!(
            fs::metadata(&another).unwrap().len()
                < fs::metadata(src.join("один.jpg")).unwrap().len()
        );
        assert_eq!(fs::read_dir(another.parent().unwrap()).unwrap().count(), 4);
        assert_eq!(fs::read_dir(&dest).unwrap().count(), 2);
        fs::remove_dir_all(&dir).unwrap();
    }
}

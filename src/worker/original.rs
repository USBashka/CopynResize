use super::*;
use crate::codec::Encoded;
use windows::Win32::{
    Foundation::GENERIC_READ,
    Storage::FileSystem::{
        FileDispositionInfo, SetFileInformationByHandle, DELETE, FILE_DISPOSITION_INFO,
        FILE_SHARE_READ,
    },
    System::Com::CoCreateGuid,
};

fn open(path: &Path, delete: bool) -> Result<File, String> {
    let access = GENERIC_READ.0 | if delete { DELETE.0 } else { 0 };
    File::options()
        .read(true)
        .access_mode(access)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .map_err(|e| describe(path, e))
}

pub(super) fn prepare(paths: &[PathBuf], control: &Control) -> Result<Vec<Photo<'static>>, String> {
    let mut photos = Vec::with_capacity(paths.len());
    let mut seen = std::collections::HashSet::new();
    for (i, path) in paths.iter().enumerate() {
        control.update(tr("Проверка фотографий"), path, i, paths.len())?;
        if !path.is_absolute() || !photo(path) || !plain(path)?.is_file() {
            return Err(arg("Выберите файл фотографии «{}».", leaf(path)));
        }
        let file = open(path, false)?;
        let id = identity(&file).map_err(|e| describe(path, e))?;
        let meta = file.metadata().map_err(|e| describe(path, e))?;
        if !seen.insert(id) {
            return Err(arg("Повторно выбрано фото «{}».", leaf(path)));
        }
        photos.push(Photo {
            target: Target::Original {
                modified: meta.last_write_time(),
            },
            id,
            path: path.clone(),
            size: meta.len(),
        });
    }
    Ok(photos)
}

impl Photo<'_> {
    pub(super) fn lock_original(&self, modified: u64, delete: bool) -> Result<File, String> {
        let path = &self.path;
        let f = open(path, delete)?;
        let meta = f.metadata().map_err(|e| describe(path, e))?;
        if identity(&f).map_err(|e| describe(path, e))? != self.id
            || meta.len() != self.size
            || meta.last_write_time() != modified
        {
            return Err(arg(
                "Файл «{}» был изменён. Выберите его заново.",
                leaf(path),
            ));
        }
        if meta.permissions().readonly() {
            return Err(arg("«{}» доступен только для чтения.", leaf(path)));
        }
        Ok(f)
    }

    pub(super) fn replace(
        &self,
        modified: u64,
        lock: File,
        encoded: &Encoded,
        control: &Control,
    ) -> Result<(), String> {
        let path = &self.path;
        let write = |f: &mut File| {
            control.check()?;
            f.write_all(&encoded.data)
                .and_then(|_| f.sync_all())
                .map_err(|e| describe(path, e))?;
            control.check()
        };
        if let Some(ext) = encoded.ext {
            // Different extensions require two names. Never remove by path after unlocking it.
            let output = converted_path(path, ext)?;
            drop(lock);
            let original = self.lock_original(modified, true)?;
            return write_new(&output, |out| {
                write(out)?;
                let delete = FILE_DISPOSITION_INFO { DeleteFile: true };
                unsafe {
                    SetFileInformationByHandle(
                        HANDLE(original.as_raw_handle()),
                        FileDispositionInfo,
                        std::ptr::from_ref(&delete).cast(),
                        std::mem::size_of_val(&delete) as u32,
                    )
                }
                .map_err(|e| format!("«{}» — {}", leaf(path), e.message()))
            });
        }

        // Keep the source locked while preparing the complete replacement in the same directory.
        // Never truncate the original, even on cancellation or when the volume runs out of space.
        let token = unsafe { CoCreateGuid() }.map_err(|e| e.message())?;
        let pending = path.with_file_name(format!(".cnr-{token:?}.tmp"));
        write_new(&pending, write)?;
        drop(lock);
        let commit = || {
            control.check()?;
            drop(self.lock_original(modified, false)?);
            fs::rename(&pending, path).map_err(|e| describe(path, e))
        };
        let result = commit();
        if result.is_err() {
            let _ = fs::remove_file(pending);
        }
        result
    }
}

use super::*;
use std::collections::HashSet;

/// Probe a single component only after its parent has been checked.
fn existing_dir(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 => {
            Err(arg("«{}» — ссылка. Выберите обычную папку.", leaf(path)))
        }
        Ok(meta) if meta.is_dir() => Ok(true),
        Ok(_) => Err(arg(
            "Имя «{}» занято файлом. Укажите другое имя папки.",
            leaf(path),
        )),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(describe(path, e)),
    }
}

// Also compare physical identities when a mapped drive and a UNC path refer to the same folder.
fn directory_id(path: &Path) -> Option<FileId> {
    use windows::Win32::Storage::FileSystem::FILE_FLAG_BACKUP_SEMANTICS;
    let f = File::options()
        .read(true)
        .access_mode(0)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    unsafe { GetFileInformationByHandle(HANDLE(f.as_raw_handle()), &mut info).ok()? };
    // Some network providers do not supply a file ID.
    if info.nFileIndexHigh == 0 && info.nFileIndexLow == 0 {
        return None;
    }
    Some(FileId(
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ))
}

/// Reuse ordinary folders, but never let a merge copy a tree onto itself or into a child.
/// The input list is in parent-before-child order, including the source folder itself.
pub(super) fn directories(
    source: &Path,
    dest: &Path,
    dirs: &[PathBuf],
    control: &Control,
) -> Result<bool, String> {
    let mut missing = Vec::new();
    let mut merging = false;
    let exists = existing_dir(dest)?;
    if exists {
        let src = fs::canonicalize(source).map_err(|e| describe(source, e))?;
        let outer = fs::canonicalize(dest).map_err(|e| describe(dest, e))?;
        let id = directory_id(&src);
        let same_dir = |p: &Path| id.is_some() && directory_id(p) == id;
        let overlap = tr("Нельзя копировать исходную папку саму в себя.");
        if within(&src, &outer) || same_dir(&outer) {
            return Err(overlap.into());
        }
        let root = dest.join(&dirs[0]);
        merging = existing_dir(&root)?;
        if merging {
            let actual = fs::canonicalize(&root).map_err(|e| describe(&root, e))?;
            if within(&src, &actual) || within(&actual, &src) || same_dir(&actual) {
                return Err(overlap.into());
            }
        }
    } else {
        missing.push(dest.to_owned());
    }
    // Complete the checks before writing anything, including empty folders.
    for (i, rel) in dirs.iter().enumerate() {
        control.check()?;
        let path = dest.join(rel);
        if !merging || (i != 0 && !existing_dir(&path)?) {
            missing.push(path);
        }
    }
    for path in missing {
        control.check()?;
        fs::create_dir(&path).map_err(|e| describe(&path, e))?;
    }
    Ok(merging)
}

pub(super) type Reserved = HashSet<String>;

// A generated name such as "Фото (2).jpg" must not displace a later source file of that name.
pub(super) fn reserve_names(dest: &Path, files: &[(PathBuf, PathBuf)]) -> Reserved {
    files
        .iter()
        .map(|(_, rel)| dest.join(rel).to_string_lossy().to_uppercase())
        .collect()
}

pub(super) fn numbered_path(path: &Path, n: usize) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(format!(" ({n})"));
    if let Some(ext) = path.extension() {
        name.push(".");
        name.push(ext);
    }
    path.with_file_name(name)
}

pub(super) fn create_copy(
    desired: &Path,
    reserved: Option<&Reserved>,
    control: &Control,
) -> Result<(PathBuf, File), String> {
    let mut path = desired.to_owned();
    for n in 1..=10001 {
        control.check()?;
        if n > 1 {
            path = numbered_path(desired, n);
            if reserved.is_some_and(|r| r.contains(&path.to_string_lossy().to_uppercase())) {
                continue;
            }
        }
        // CREATE_NEW is the final authority, including on a shared drive with concurrent writers.
        match create_file(&path) {
            Ok(f) => return Ok((path, f)),
            Err(e)
                if reserved.is_some()
                    && (e.kind() == io::ErrorKind::AlreadyExists
                        || (e.kind() == io::ErrorKind::PermissionDenied
                            && fs::symlink_metadata(&path).is_ok())) => {}
            Err(e) => return Err(describe(&path, e)),
        }
    }
    Err(arg("Слишком много копий «{}».", leaf(desired)))
}

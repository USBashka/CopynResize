use crate::{
    artwork::{pixels, Thumbnail, EDGE},
    codec::{orientation, Imaging},
    model::{photo, Selection},
};
use std::{
    fs,
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};
use windows::{
    core::{Interface, Result},
    Win32::{
        Foundation::E_INVALIDARG,
        Graphics::Imaging::*,
        Storage::FileSystem::{FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT},
        System::Com::IStream,
    },
};

pub struct Preview {
    pub result: mpsc::Receiver<Vec<u8>>,
    stop: Arc<AtomicBool>,
    until: Instant,
}

impl Preview {
    pub fn spawn(source: Selection) -> Option<Self> {
        let (tx, result) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let until = Instant::now() + Duration::from_secs(12);
        std::thread::Builder::new()
            .name("Preview".into())
            .spawn(move || {
                let cancelled = || flag.load(Ordering::Relaxed) || Instant::now() > until;
                if let Some(icon) = load(&source, &cancelled) {
                    let _ = tx.send(icon);
                }
            })
            .ok()?;
        Some(Self {
            result,
            stop,
            until,
        })
    }
    pub fn expired(&self) -> bool {
        Instant::now() >= self.until
    }
}

impl Drop for Preview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

// Keep decoder memory and file handles off the window thread. In-place compression
// must never wait for the icon decoder to release an original.
fn thumbnail(codec: &Imaging, path: &Path) -> Option<Thumbnail> {
    const MAX: u64 = 64 * 1024 * 1024;
    let file = fs::File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(path)
        .ok()?;
    let m = file.metadata().ok()?;
    if m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 || !m.is_file() || m.len() > MAX {
        return None;
    }
    let mut bytes = Vec::new();
    bytes.try_reserve_exact(m.len() as usize).ok()?;
    file.take(MAX + 1).read_to_end(&mut bytes).ok()?;
    if bytes.is_empty() || bytes.len() as u64 > MAX {
        return None;
    }
    decode(codec, &bytes).ok()
}

fn decode(codec: &Imaging, bytes: &[u8]) -> Result<Thumbnail> {
    unsafe {
        let f = &codec.factory;
        let stream = f.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let input: IStream = stream.cast()?;
        let decoder =
            f.CreateDecoderFromStream(&input, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        if decoder.GetFrameCount()? != 1 {
            return Err(E_INVALIDARG.into());
        }
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 200_000_000 {
            return Err(E_INVALIDARG.into());
        }
        let orientation = orientation(&frame);
        let source: IWICBitmapSource = frame
            .GetThumbnail()
            .and_then(|bmp| {
                let (mut tw, mut th) = (0, 0);
                bmp.GetSize(&mut tw, &mut th)?;
                if tw.min(th) < 72 {
                    return Err(windows::core::Error::from(E_INVALIDARG));
                }
                w = tw;
                h = th;
                Ok(bmp)
            })
            .or_else(|_| frame.cast())?;
        let side = w.min(h);
        let clip = f.CreateBitmapClipper()?;
        clip.Initialize(
            &source,
            &WICRect {
                X: ((w - side) / 2) as i32,
                Y: ((h - side) / 2) as i32,
                Width: side as i32,
                Height: side as i32,
            },
        )?;
        let scaler = f.CreateBitmapScaler()?;
        scaler.Initialize(
            &clip,
            EDGE as u32,
            EDGE as u32,
            WICBitmapInterpolationModeFant,
        )?;
        let rgba_src = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &scaler)?;
        let mut rgba = vec![0; 4 * EDGE * EDGE];
        rgba_src.CopyPixels(std::ptr::null(), (4 * EDGE) as u32, &mut rgba)?;
        Ok(Thumbnail { rgba, orientation })
    }
}
fn load(source: &Selection, cancelled: &dyn Fn() -> bool) -> Option<Vec<u8>> {
    let codec = Imaging::new().ok()?;
    let mut frames = Vec::new();
    match source {
        Selection::Photos(paths) => {
            for path in paths {
                if cancelled() {
                    return None;
                }
                if let Some(frame) = thumbnail(&codec, path) {
                    frames.push(frame);
                }
                if frames.len() == 2 {
                    break;
                }
            }
        }
        Selection::Folder(root) => {
            let mut queue = vec![root.clone()];
            'scan: while let Some(dir) = queue.pop() {
                if cancelled() {
                    return None;
                }
                let Ok(m) = fs::symlink_metadata(&dir) else {
                    continue;
                };
                if !m.is_dir() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
                    continue;
                }
                let Ok(entries) = fs::read_dir(&dir) else {
                    continue;
                };
                let mut files = Vec::new();
                let mut subdirs = Vec::new();
                for e in entries.flatten() {
                    if cancelled() {
                        return None;
                    }
                    let Ok(t) = e.file_type() else {
                        continue;
                    };
                    if t.is_dir() {
                        subdirs.push(e.path());
                    } else if t.is_file() && photo(&e.path()) {
                        files.push(e.path());
                    }
                }
                let key = |p: &PathBuf| {
                    p.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase()
                };
                files.sort_by_cached_key(key);
                for p in files {
                    if cancelled() {
                        return None;
                    }
                    if let Some(frame) = thumbnail(&codec, &p) {
                        frames.push(frame);
                        break 'scan;
                    }
                }
                subdirs.sort_by_cached_key(key);
                queue.extend(subdirs.into_iter().rev());
            }
        }
    }
    if frames.is_empty() || cancelled() {
        None
    } else {
        Some(pixels(112, source.folder(), &frames))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn previews_keep_masks_and_use_two_distinct_inputs() {
        let a = PathBuf::from("fixtures/turned.jpg");
        let b = PathBuf::from("fixtures/details.jpg");
        let before = fs::read(&a).unwrap();
        let two = load(&Selection::Photos(vec![a.clone(), b.clone()]), &|| false).unwrap();
        let one = load(&Selection::Photos(vec![a.clone()]), &|| false).unwrap();
        let other = load(&Selection::Photos(vec![b, a.clone()]), &|| false).unwrap();
        let fallback = pixels(112, false, &[]);
        assert_ne!(one, fallback);
        assert_ne!(one, two);
        assert_ne!(two, other);
        assert!(two
            .chunks_exact(4)
            .zip(fallback.chunks_exact(4))
            .all(|(a, b)| a[3] == b[3]));
        assert_eq!(fs::read(&a).unwrap(), before);
        let source = Selection::Folder(PathBuf::from("fixtures"));
        let folder = load(&source, &|| false).unwrap();
        assert_ne!(folder, pixels(112, true, &[]));
        assert!(load(&source, &|| true).is_none());
    }
}

use super::{codec::Imaging, model::*, worker::*};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::Ordering,
};
use windows::{
    core::HSTRING,
    Win32::{Foundation::GENERIC_READ, Graphics::Imaging::*, System::Com::CoCreateGuid},
};

#[test]
fn idle_frames_and_scale_factors() {
    use rusterize::{Engine, Event, Viewport};
    for (input, h) in [
        (None, 292.),
        (
            Some(Selection::Folder(PathBuf::from(r"D:\Дело\Съёмка"))),
            424.,
        ),
        (
            Some(Selection::Photos(vec![PathBuf::from(r"D:\Снимок.jpg")])),
            350.,
        ),
    ] {
        let mut engine = Engine::new(crate::ui::App::new(input));
        for scale in [1., 1.25, 1.5, 2.] {
            engine.dispatch(Event::Resize(Viewport::new(548., h, scale)));
            assert!(!engine.frame(0.).unwrap().commands().is_empty());
            assert!(!engine.needs_redraw());
            assert!(!engine.is_animating());
        }
    }
}

struct Case(PathBuf);
impl Case {
    fn new() -> Self {
        let root =
            std::env::temp_dir().join(format!("cnr-test-{:?}", unsafe { CoCreateGuid().unwrap() }));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("Съёмка")).unwrap();
        fs::create_dir(root.join("Ресо Юг")).unwrap();
        Self(root)
    }
    fn job(&self) -> Job {
        Job {
            source: Selection::Folder(self.0.join("Съёмка")),
            dest: Settings {
                ui: Default::default(),
                parent: self.0.join("Ресо Юг"),
                recent: Vec::new(),
                options: Options {
                    height: 150,
                    quality: 82,
                },
            },
            name: "Ресо Съёмка ".into(),
        }
    }
    fn selected(&self, paths: Vec<PathBuf>) -> Job {
        let mut j = self.job();
        j.source = Selection::Photos(paths);
        j.dest.parent = j.source.default_parent(&j.dest).to_owned();
        j.name.clear();
        j
    }
    fn put(&self, file: &str, fixture: &str) -> PathBuf {
        let path = self.0.join("Съёмка").join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::copy(Path::new("fixtures").join(fixture), &path).unwrap();
        path
    }
    fn untouched(&self) {
        assert_eq!(fs::read_dir(self.0.join("Ресо Юг")).unwrap().count(), 0);
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pixels(p: &Path) -> (u32, u32, Vec<u8>) {
    let codec = Imaging::new().unwrap();
    unsafe {
        let d = codec
            .factory
            .CreateDecoderFromFilename(
                &HSTRING::from(p.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )
            .unwrap();
        let f = d.GetFrame(0).unwrap();
        let src = WICConvertBitmapSource(&GUID_WICPixelFormat32bppRGBA, &f).unwrap();
        let (mut w, mut h) = (0, 0);
        src.GetSize(&mut w, &mut h).unwrap();
        let mut bytes = vec![0; (w * h * 4) as usize];
        src.CopyPixels(std::ptr::null(), 4 * w, &mut bytes).unwrap();
        (w, h, bytes)
    }
}

#[test]
fn folder_structure_and_rotation() {
    let c = Case::new();
    let src = c.put("2/Проба.JPG", "turned.jpg");
    let original = fs::read(&src).unwrap();
    let j = c.job();
    fs::create_dir(j.source.first().join("Пустая")).unwrap();
    fs::write(j.source.first().join("файл.txt"), [1, 2, 3, 4]).unwrap();
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!((r.processed, r.files), (1, 2), "{r:?}");
    assert_eq!(r.path, j.dest.parent.join("Ресо Съёмка"));
    let root = r.path.join("Съёмка");
    assert!(root.join("Пустая").is_dir());
    assert_eq!(fs::read(root.join("файл.txt")).unwrap(), [1, 2, 3, 4]);
    let (w, h, data) = pixels(&root.join("2/Проба.JPG"));
    assert_eq!((w, h), (113, 150));
    assert!(data[2] > 190 && data[0] < 50);
    assert_eq!(fs::read(src).unwrap(), original);
    assert_eq!(fs::read_dir(r.path).unwrap().count(), 1);
    assert_eq!(fs::read_dir(j.dest.parent).unwrap().count(), 1);
}
#[test]
fn only_selected_and_alpha() {
    let c = Case::new();
    let mut j = c.job();
    let a = c.put("а.jpg", "details.jpg");
    let b = c.put("б.png", "alpha.png");
    c.put("в.jpg", "turned.jpg");
    let before = fs::read(&a).unwrap();
    j.source = Selection::Photos(vec![a.clone(), b]);
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!(r.processed, 2, "{r:?}");
    assert_eq!(r.path, j.dest.parent);
    assert_eq!(fs::read(a).unwrap(), before);
    assert!(r.path.join("а.jpg").exists());
    assert!(!r.path.join("в.jpg").exists());
    let (w, h, data) = pixels(&r.path.join("б.png"));
    assert_eq!((w, h), (113, 150));
    assert!((110..=120).contains(&data[3]));
    assert_eq!(fs::read_dir(r.path).unwrap().count(), 2);
}
#[test]
fn replaces_exact_selection_in_place() {
    let c = Case::new();
    let a = c.put("а.JPG", "details.jpg");
    let b = c.put("б.png", "alpha.png");
    let other = c.put("рядом.jpg", "turned.jpg");
    let keep = fs::read(&other).unwrap();
    let j = c.selected(vec![a.clone(), b.clone()]);
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!(r.path, a.parent().unwrap());
    assert_eq!((r.processed, r.skipped, r.files), (2, 0, 2), "{r:?}");
    assert_eq!(pixels(&a).1, 150);
    let (_, h, data) = pixels(&b);
    assert_eq!(h, 150);
    assert!((110..=120).contains(&data[3]));
    assert_eq!(fs::read(other).unwrap(), keep);
    assert_eq!(fs::read_dir(r.path).unwrap().count(), 3);
    c.untouched();
}

#[test]
fn mixed_parents_keep_equal_filenames_in_their_own_dirs() {
    let c = Case::new();
    let a = c.put("1/кадр.jpg", "details.jpg");
    let b = c.put("2/кадр.jpg", "turned.jpg");
    let j = c.selected(vec![a.clone(), b.clone()]);
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!(r.processed, 2, "{r:?}");
    assert_eq!(pixels(&a).1, 150);
    assert_eq!(pixels(&b).1, 150);
    assert_eq!(fs::read_dir(a.parent().unwrap()).unwrap().count(), 1);
    assert_eq!(fs::read_dir(b.parent().unwrap()).unwrap().count(), 1);
    c.untouched();
}

#[test]
fn replacement_skips_unreadable_or_protected_files() {
    let c = Case::new();
    let a = c.put("закрыт.jpg", "details.jpg");
    let b = c.put("кадры.png", "animation.png");
    let d = c.put("выдержка.jpg", "turned.jpg");
    let broken = a.with_file_name("не фото.jpg");
    fs::write(&broken, b"broken").unwrap();
    let original = fs::read(&a).unwrap();
    let png = fs::read(&b).unwrap();
    let perms = fs::metadata(&a).unwrap().permissions();
    let mut readonly = perms.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&a, readonly).unwrap();
    let j = c.selected(vec![a.clone(), b.clone(), broken.clone(), d.clone()]);
    let r = process(&j, &Control::default()).unwrap();
    fs::set_permissions(&a, perms).unwrap();
    assert_eq!((r.skipped, r.processed), (3, 1), "{r:?}");
    assert_eq!(fs::read(a).unwrap(), original);
    assert_eq!(fs::read(b).unwrap(), png);
    assert_eq!(fs::read(broken).unwrap(), b"broken");
    assert_eq!(pixels(&d).1, 150);
    assert_eq!(fs::read_dir(r.path).unwrap().count(), 4);
}

#[test]
fn cancelled_or_locked_replacement_leaves_no_files() {
    use std::os::windows::fs::OpenOptionsExt;
    let c = Case::new();
    let a = c.put("фото.jpg", "details.jpg");
    let original = fs::read(&a).unwrap();
    let j = c.selected(vec![a.clone()]);
    let ctl = Control::default();
    ctl.stop.store(true, Ordering::Release);
    assert_eq!(process(&j, &ctl).unwrap_err(), STOP);
    let lock = fs::File::options()
        .read(true)
        .share_mode(1)
        .open(&a)
        .unwrap();
    let result = process(&j, &Control::default()).unwrap();
    assert_eq!(result.skipped, 1, "{result:?}");
    drop(lock);
    assert_eq!(fs::read(a).unwrap(), original);
    assert_eq!(fs::read_dir(j.dest.parent).unwrap().count(), 1);
    c.untouched();
}

#[test]
fn original_conversion_never_clobbers_neighbour() {
    let c = Case::new();
    let a = c.put("одно.bmp", "same.bmp");
    let b = c.put("одно.jpg", "details.jpg");
    let saved = fs::read(&b).unwrap();
    let j = c.selected(vec![a.clone()]);
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!(r.processed, 1, "{r:?}");
    assert!(!a.exists());
    assert_eq!(fs::read(b).unwrap(), saved);
    assert_eq!(pixels(&r.path.join("одно (2).jpg")).1, 150);
    assert_eq!(fs::read_dir(r.path).unwrap().count(), 2);
}

#[test]
fn no_partial_copies_if_another_location_has_same_name() {
    let c = Case::new();
    let a = c.put("а.jpg", "details.jpg");
    let b = c.put("б.jpg", "turned.jpg");
    let mut j = c.job();
    j.source = Selection::Photos(vec![a, b]);
    let existing = j.dest.parent.join("б.jpg");
    fs::write(&existing, b"other").unwrap();
    assert!(process(&j, &Control::default()).is_err());
    assert_eq!(fs::read(existing).unwrap(), b"other");
    assert_eq!(fs::read_dir(j.dest.parent).unwrap().count(), 1);
}

#[test]
fn smaller_not_upscaled_and_quality_works() {
    let c = Case::new();
    let mut j = c.job();
    let a = c.put("м.jpg", "details.jpg");
    j.source = Selection::Photos(vec![a.clone()]);
    j.dest.options.height = 1080;
    j.dest.options.quality = 40;
    let low = process(&j, &Control::default()).unwrap();
    let (w, h, _) = pixels(&low.path.join("м.jpg"));
    assert_eq!((w, h), (360, 480));
    j.dest.parent = c.0.join("Другой");
    fs::create_dir(&j.dest.parent).unwrap();
    j.dest.options.quality = 92;
    let high = process(&j, &Control::default()).unwrap();
    assert!(low.after < high.after && high.after < high.before);
    j.dest.parent = c.0.join("Третий");
    fs::create_dir(&j.dest.parent).unwrap();
    j.dest.options.quality = 100;
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!(r.kept, 1);
    assert_eq!(
        fs::read(r.path.join("м.jpg")).unwrap(),
        fs::read(a).unwrap()
    );
}
#[test]
fn reuse_existing_case_and_only_compress_new_images() {
    let c = Case::new();
    let j = c.job();
    let source = c.put("кузов/снимок.jpg", "details.jpg");
    let before = fs::read(&source).unwrap();
    let dir = j.dest.parent.join(j.name.trim());
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("keep"), "важно").unwrap();
    fs::copy(&source, dir.join("прежнее.jpg")).unwrap();
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!(r.path, dir);
    assert_eq!((r.processed, r.files, r.numbered), (1, 1, 0));
    assert_eq!(pixels(&dir.join("Съёмка/кузов/снимок.jpg")).1, 150);
    assert_eq!(fs::read(source).unwrap(), before);
    assert_eq!(fs::read(dir.join("прежнее.jpg")).unwrap(), before);
    assert_eq!(fs::read_to_string(dir.join("keep")).unwrap(), "важно");
    assert_eq!(fs::read_dir(dir).unwrap().count(), 3);
    assert_eq!(fs::read_dir(&j.dest.parent).unwrap().count(), 1);
}
#[test]
fn merges_subfolders_without_touching_existing_files() {
    let c = Case::new();
    let j = c.job();
    let image = c.put("Фото/А.JPG", "details.jpg");
    c.put("Фото/А (2).JPG", "turned.jpg");
    c.put("Фото/папка/Б.png", "alpha.png");
    fs::create_dir(j.source.first().join("Пустая")).unwrap();
    fs::write(j.source.first().join("акт"), b"new").unwrap();
    let root = j.dest.parent.join(j.name.trim()).join("Съёмка");
    let nested = root.join("Фото");
    fs::create_dir_all(&nested).unwrap();
    let existing = nested.join("а.jpg");
    fs::copy("fixtures/turned.jpg", &existing).unwrap();
    fs::copy("fixtures/details.jpg", nested.join("А (3).JPG")).unwrap();
    fs::copy("fixtures/details.jpg", nested.join("сосед.jpg")).unwrap();
    fs::write(root.join("акт"), b"old").unwrap();
    let snapshot = fs::read(&existing).unwrap();
    let unchanged = fs::read(&image).unwrap();
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!((r.processed, r.files, r.numbered), (3, 4, 2), "{r:?}");
    assert_eq!(fs::read(existing).unwrap(), snapshot);
    assert_eq!(fs::read(nested.join("сосед.jpg")).unwrap(), unchanged);
    assert_eq!(fs::read(nested.join("А (3).JPG")).unwrap(), unchanged);
    assert_eq!(fs::read(image).unwrap(), unchanged);
    assert_eq!(fs::read(root.join("акт")).unwrap(), b"old");
    assert_eq!(fs::read(root.join("акт (2)")).unwrap(), b"new");
    assert_eq!(pixels(&nested.join("А (4).JPG")).1, 150);
    assert_eq!(pixels(&nested.join("А (2).JPG")).1, 150);
    assert_eq!(pixels(&nested.join("папка/Б.png")).1, 150);
    assert!(root.join("Пустая").is_dir());
    assert_eq!(fs::read_dir(&r.path).unwrap().count(), 1);
    assert_eq!(fs::read_dir(&nested).unwrap().count(), 6);
}
#[test]
fn second_copy_uses_same_folders_and_keeps_first_result() {
    let c = Case::new();
    let mut j = c.job();
    c.put("фото.jpg", "details.jpg");
    let r = process(&j, &Control::default()).unwrap();
    let root = r.path.join("Съёмка");
    let old = fs::read(root.join("фото.jpg")).unwrap();
    j.dest.options.height = 80;
    let r2 = process(&j, &Control::default()).unwrap();
    assert_eq!(r2.path, r.path);
    assert_eq!(r2.numbered, 1);
    assert_eq!(fs::read(root.join("фото.jpg")).unwrap(), old);
    assert_eq!(pixels(&root.join("фото (2).jpg")).1, 80);
    assert_eq!(fs::read_dir(root).unwrap().count(), 2);
}
#[test]
fn folder_name_occupied_by_file_is_rejected_before_copying() {
    let c = Case::new();
    let j = c.job();
    c.put("внутри/а.jpg", "details.jpg");
    fs::create_dir(j.source.first().join("пустая")).unwrap();
    let dest = j.dest.parent.join(j.name.trim());
    fs::write(&dest, b"keep").unwrap();
    assert!(process(&j, &Control::default())
        .unwrap_err()
        .contains("файлом"));
    assert_eq!(fs::read(&dest).unwrap(), b"keep");
    fs::remove_file(&dest).unwrap();
    let nested = dest.join("Съёмка");
    fs::create_dir_all(&nested).unwrap();
    fs::write(nested.join("внутри"), b"keep").unwrap();
    assert!(process(&j, &Control::default())
        .unwrap_err()
        .contains("файлом"));
    assert_eq!(fs::read(nested.join("внутри")).unwrap(), b"keep");
    assert_eq!(fs::read_dir(nested).unwrap().count(), 1);
}
#[test]
fn merge_never_copies_over_the_source_itself() {
    let c = Case::new();
    let mut j = c.job();
    let original = c.put("а.jpg", "details.jpg");
    let snapshot = fs::read(&original).unwrap();
    j.dest.parent = c.0.clone();
    j.name = "Съёмка".into();
    assert!(process(&j, &Control::default()).is_err());
    j.dest.parent = c.0.parent().unwrap().to_owned();
    j.name = leaf(&c.0);
    assert!(process(&j, &Control::default()).is_err());
    assert_eq!(fs::read(original).unwrap(), snapshot);
    assert_eq!(fs::read_dir(j.source.first()).unwrap().count(), 1);
}
#[test]
fn rejects_recursive_and_missing_paths() {
    let c = Case::new();
    let mut j = c.job();
    for dir in [
        j.source.first().to_owned(),
        j.source.first().join("внутри"),
        c.0.join("нет"),
    ] {
        if dir.ends_with("внутри") {
            fs::create_dir(&dir).unwrap();
        }
        j.dest.parent = dir.clone();
        assert!(process(&j, &Control::default()).is_err());
        assert!(!dir.join(j.name.trim()).exists());
    }
    c.untouched();
}
#[test]
fn corrupt_and_multipage_kept() {
    let c = Case::new();
    let j = c.job();
    let a = c.put("много.tif", "multipage.tiff");
    fs::write(j.source.first().join("не фото.JPG"), b"broken").unwrap();
    c.put("ок.jpg", "details.jpg");
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!((r.skipped, r.processed), (2, 1));
    let dir = r.path.join("Съёмка");
    assert_eq!(
        fs::read(dir.join("много.tif")).unwrap(),
        fs::read(a).unwrap()
    );
    assert_eq!(fs::read(dir.join("не фото.JPG")).unwrap(), b"broken");
}
#[test]
fn animation_is_not_flattened() {
    let c = Case::new();
    let a = c.put("Кадры.png", "animation.png");
    let r = process(&c.job(), &Control::default()).unwrap();
    assert_eq!(r.skipped, 1);
    assert_eq!(
        fs::read(a).unwrap(),
        fs::read(r.path.join("Съёмка/Кадры.png")).unwrap()
    );
}

#[test]
fn converted_extension_collision() {
    let c = Case::new();
    let j = c.job();
    c.put("одно.bmp", "same.bmp");
    c.put("одно.jpg", "details.jpg");
    let r = process(&j, &Control::default()).unwrap();
    assert_eq!(r.processed, 2, "{r:?}");
    let dir = r.path.join("Съёмка");
    assert!(dir.join("одно.jpg").exists());
    assert!(dir.join("одно (2).jpg").exists());
}
#[test]
fn cancel_and_failure_clean_up() {
    let c = Case::new();
    let mut j = c.job();
    let flag = Control::default();
    let a = c.put("а.jpg", "details.jpg");
    flag.stop.store(true, Ordering::Release);
    assert_eq!(process(&j, &flag).unwrap_err(), STOP);
    c.untouched();
    j.source = Selection::Photos(vec![a.clone(), a]);
    assert!(process(&j, &Control::default()).is_err());
    c.untouched();
}
#[test]
fn cancel_during_copy() {
    let c = Case::new();
    let j = c.job();
    let f = fs::File::create(j.source.first().join("данные.dat")).unwrap();
    f.set_len(96 * 1024 * 1024).unwrap();
    drop(f);
    let task = Task::spawn(j.clone()).unwrap();
    let start = std::time::Instant::now();
    loop {
        if j.dest
            .parent
            .join(j.name.trim())
            .join("Съёмка/данные.dat")
            .exists()
        {
            break;
        }
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    task.cancel();
    assert_eq!(
        task.result
            .recv_timeout(std::time::Duration::from_secs(3))
            .unwrap()
            .unwrap_err(),
        STOP
    );
    let dest = j.dest.parent.join(j.name.trim()).join("Съёмка");
    assert!(dest.is_dir());
    assert!(!dest.join("данные.dat").exists());
    assert_eq!(fs::read_dir(j.dest.parent).unwrap().count(), 1);
}

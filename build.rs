use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

#[path = "src/artwork.rs"]
mod artwork;
use artwork::pixels;

fn icon(out: &Path) {
    let sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128];
    let mut file = vec![0, 0, 1, 0, sizes.len() as u8, 0];
    let mut data = Vec::new();
    for size in sizes {
        let rgba = pixels(size, true, &[]);
        let mut dib = Vec::new();
        for n in [
            40u32,
            size as u32,
            2 * size as u32,
            0x00200001,
            0,
            0,
            0,
            0,
            0,
            0,
        ] {
            dib.extend(n.to_le_bytes());
        }
        for row in rgba.chunks(size * 4).rev() {
            for p in row.chunks_exact(4) {
                dib.extend([p[2], p[1], p[0], p[3]]);
            }
        }
        dib.resize(dib.len() + size.div_ceil(32) * 4 * size, 0);
        file.extend([size as u8, size as u8, 0, 0, 1, 0, 32, 0]);
        file.extend((dib.len() as u32).to_le_bytes());
        file.extend(((6 + 16 * sizes.len() + data.len()) as u32).to_le_bytes());
        data.extend(dib);
    }
    file.extend(data);
    fs::write(out.join("app.ico"), file).unwrap();
    fs::write(out.join("folder.rgba"), pixels(112, true, &[])).unwrap();
    fs::write(out.join("photo.rgba"), pixels(112, false, &[])).unwrap();
}

fn main() {
    for file in ["build.rs", "src/artwork.rs", "app.manifest", "app.rc"] {
        println!("cargo:rerun-if-changed={file}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    icon(&out);
    fs::copy("app.manifest", out.join("app.manifest")).unwrap();
    fs::copy("app.rc", out.join("app.rc")).unwrap();
    let kits =
        PathBuf::from(env::var_os("ProgramFiles(x86)").unwrap()).join(r"Windows Kits\10\bin");
    let rc = fs::read_dir(kits)
        .unwrap()
        .flatten()
        .map(|e| e.path().join(r"x64\rc.exe"))
        .filter(|p| p.is_file())
        .max()
        .expect("Windows SDK rc.exe");
    let status = Command::new(rc)
        .current_dir(&out)
        .args(["/nologo", "/fo", "app.res", "app.rc"])
        .status()
        .unwrap();
    assert!(status.success());
    println!("cargo:rustc-link-arg={}", out.join("app.res").display());
}

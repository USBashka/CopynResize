use crate::locale::tr;
use crate::model::Options;
use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
    ptr::null,
};
use windows::{
    core::{w, Error, Interface, Result, HSTRING, PWSTR},
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, E_OUTOFMEMORY, GENERIC_READ},
        Graphics::Imaging::*,
        System::{
            Com::{
                StructuredStorage::{PROPBAG2, PROPVARIANT},
                *,
            },
            Variant::VARIANT,
        },
        UI::Shell::SHCreateMemStream,
    },
};

pub struct Imaging {
    pub(crate) factory: IWICImagingFactory,
    _apartment: Apartment,
}

pub struct Apartment;
impl Apartment {
    pub fn start(mode: COINIT) -> Result<Self> {
        unsafe {
            CoInitializeEx(None, mode).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

pub struct Encoded {
    pub resized: bool,
    pub ext: Option<&'static str>,
    pub data: Vec<u8>,
}

// Some system decoders expose only the first frame of an animated container.
fn animated(input: &Path) -> io::Result<bool> {
    let mut file = BufReader::new(File::open(input)?);
    let mut header = [0; 8];
    file.read_exact(&mut header)?;
    if header == *b"\x89PNG\r\n\x1a\n" {
        for _ in 0..4096 {
            file.read_exact(&mut header)?;
            match &header[4..] {
                b"acTL" => return Ok(true),
                b"IDAT" | b"IEND" => return Ok(false),
                _ => {}
            }
            let size = u32::from_be_bytes(header[..4].try_into().unwrap());
            file.seek(SeekFrom::Current(i64::from(size) + 4))?;
        }
        return Err(io::Error::other(tr("Слишком много блоков PNG.")));
    }
    if &header[..4] == b"RIFF" {
        let mut chunk = [0; 13];
        file.read_exact(&mut chunk)?;
        return Ok(&chunk[..8] == b"WEBPVP8X" && chunk[12] & 2 != 0);
    }
    Ok(false)
}

fn scaled(w: u32, h: u32, orientation: u16, limit: u32) -> (u32, u32) {
    let edge = if (5..=8).contains(&orientation) { w } else { h };
    if edge <= limit {
        return (w, h);
    }
    let scale = |v: u32| ((v as u64 * limit as u64 + edge as u64 / 2) / edge as u64).max(1) as u32;
    (scale(w), scale(h))
}

pub(crate) unsafe fn orientation(frame: &IWICBitmapFrameDecode) -> u16 {
    if let Ok(reader) = frame.GetMetadataQueryReader() {
        for key in [
            w!("/app1/ifd/{ushort=274}"),
            w!("/ifd/{ushort=274}"),
            w!("/eXIf/ifd/{ushort=274}"),
        ] {
            let mut value = PROPVARIANT::default();
            if reader.GetMetadataByName(key, &mut value).is_ok() {
                if let Ok(n) = u16::try_from(&value) {
                    return n;
                }
            }
        }
    }
    1
}

impl Imaging {
    pub fn new() -> Result<Self> {
        let apartment = Apartment::start(COINIT_MULTITHREADED)?;
        let factory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
        Ok(Self {
            factory,
            _apartment: apartment,
        })
    }

    pub fn encode(&self, input: &Path, options: Options) -> Result<Encoded> {
        // Encode one photo in RAM and close the decoder before writing to the destination copy.
        unsafe {
            let f = &self.factory;
            let decoder = f.CreateDecoderFromFilename(
                &HSTRING::from(input.as_os_str()),
                None,
                GENERIC_READ,
                WICDecodeMetadataCacheOnDemand,
            )?;
            if decoder.GetFrameCount()? != 1 {
                return Err(Error::new(E_INVALIDARG, tr("Многостраничное изображение")));
            }
            let source_format = decoder.GetContainerFormat()?;
            if [GUID_ContainerFormatPng, GUID_ContainerFormatWebp].contains(&source_format)
                && animated(input).map_err(|_| Error::from(E_INVALIDARG))?
            {
                return Err(Error::new(E_INVALIDARG, tr("Анимированное изображение")));
            }
            if ![
                GUID_ContainerFormatJpeg,
                GUID_ContainerFormatPng,
                GUID_ContainerFormatBmp,
                GUID_ContainerFormatTiff,
                GUID_ContainerFormatHeif,
                GUID_ContainerFormatWebp,
            ]
            .contains(&source_format)
            {
                return Err(Error::new(E_INVALIDARG, tr("Неизвестный формат")));
            }
            let frame = decoder.GetFrame(0)?;
            let (mut width, mut height) = (0, 0);
            frame.GetSize(&mut width, &mut height)?;
            let o = orientation(&frame);
            if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 200_000_000 {
                return Err(Error::new(
                    E_INVALIDARG,
                    tr("Недопустимый размер изображения"),
                ));
            }
            let (w, h) = scaled(width, height, o, options.height);
            if u64::from(w) * u64::from(h) > 60_000_000 {
                return Err(E_OUTOFMEMORY.into());
            }
            let resized = (w, h) != (width, height);
            let mut src: IWICBitmapSource = frame.cast()?;
            let jpeg = source_format == GUID_ContainerFormatJpeg;
            if !jpeg {
                src = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &src)?;
            }
            if resized {
                let scaler = f.CreateBitmapScaler()?;
                scaler.Initialize(&src, w, h, WICBitmapInterpolationModeHighQualityCubic)?;
                src = scaler.cast()?;
            }
            if (2..=8).contains(&o) {
                // Cache only the small frame; asking a JPEG decoder for rotated scanlines is expensive.
                src = f
                    .CreateBitmapFromSource(&src, WICBitmapCacheOnLoad)?
                    .cast()?;
                let rotation = match o {
                    2 => WICBitmapTransformFlipHorizontal,
                    3 => WICBitmapTransformRotate180,
                    4 => WICBitmapTransformFlipVertical,
                    5 | 6 => WICBitmapTransformRotate90,
                    _ => WICBitmapTransformRotate270,
                };
                let rot = f.CreateBitmapFlipRotator()?;
                rot.Initialize(&src, rotation)?;
                src = rot.cast()?;
                if matches!(o, 5 | 7) {
                    let flip = f.CreateBitmapFlipRotator()?;
                    flip.Initialize(&src, WICBitmapTransformFlipHorizontal)?;
                    src = flip.cast()?;
                }
            }
            let mut out_w = 0;
            let mut out_h = 0;
            src.GetSize(&mut out_w, &mut out_h)?;
            let mut png = source_format == GUID_ContainerFormatPng;
            if !jpeg && !png {
                let cached = f.CreateBitmapFromSource(&src, WICBitmapCacheOnLoad)?;
                let rgba = WICConvertBitmapSource(&GUID_WICPixelFormat32bppBGRA, &cached)?;
                let mut row = vec![0; out_w as usize * 4];
                for y in 0..out_h {
                    let area = WICRect {
                        X: 0,
                        Y: y as i32,
                        Width: out_w as i32,
                        Height: 1,
                    };
                    rgba.CopyPixels(&area, out_w * 4, &mut row)?;
                    if row.chunks_exact(4).any(|p| p[3] != 255) {
                        png = true;
                        break;
                    }
                }
                src = cached.cast()?;
            }

            let stream = SHCreateMemStream(None).ok_or_else(|| Error::from(E_OUTOFMEMORY))?;
            let container = if png {
                GUID_ContainerFormatPng
            } else {
                GUID_ContainerFormatJpeg
            };
            let encoder = f.CreateEncoder(&container, null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut frame_out, mut bag) = (None, None);
            encoder.CreateNewFrame(&mut frame_out, &mut bag)?;
            let frame_out = frame_out.ok_or_else(|| Error::from(E_FAIL))?;
            if !png {
                let p = PROPBAG2 {
                    pstrName: PWSTR(w!("ImageQuality").0.cast_mut()),
                    ..Default::default()
                };
                let quality = VARIANT::from(options.quality as f32 / 100.0);
                bag.as_ref()
                    .ok_or_else(|| Error::from(E_FAIL))?
                    .Write(1, &p, &quality)?;
            }
            frame_out.Initialize(bag.as_ref())?;
            frame_out.SetSize(out_w, out_h)?;
            let mut pixel = if png {
                GUID_WICPixelFormat32bppBGRA
            } else {
                GUID_WICPixelFormat24bppBGR
            };
            frame_out.SetPixelFormat(&mut pixel)?;
            let data = WICConvertBitmapSource(&pixel, &src)?;
            frame_out.WriteSource(&data, null())?;
            frame_out.Commit()?;
            encoder.Commit()?;
            let mut stat = STATSTG::default();
            stream.Stat(&mut stat, STATFLAG_NONAME)?;
            let len = u32::try_from(stat.cbSize).map_err(|_| Error::from(E_OUTOFMEMORY))?;
            if len == 0 {
                return Err(E_FAIL.into());
            }
            stream.Seek(0, STREAM_SEEK_SET, None)?;
            let mut bytes = Vec::<u8>::new();
            bytes
                .try_reserve_exact(len as usize)
                .map_err(|_| Error::from(E_OUTOFMEMORY))?;
            let mut count = 0;
            stream
                .Read(bytes.as_mut_ptr().cast(), len, Some(&mut count))
                .ok()?;
            if count != len {
                return Err(E_FAIL.into());
            }
            // Read has initialized exactly 'len' reserved bytes.
            bytes.set_len(len as usize);
            let ext = input
                .extension()
                .unwrap_or_default()
                .to_string_lossy()
                .to_ascii_lowercase();
            let ext = match (png, ext.as_str()) {
                (true, "png") | (false, "jpg" | "jpeg" | "jpe" | "jfif") => None,
                (true, _) => Some("png"),
                (false, _) => Some("jpg"),
            };
            Ok(Encoded {
                resized,
                ext,
                data: bytes,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aspect_and_rotation() {
        assert_eq!(scaled(4000, 3000, 1, 1080), (1440, 1080));
        assert_eq!(scaled(4000, 3000, 6, 1080), (1080, 810));
        assert_eq!(scaled(300, 400, 1, 1080), (300, 400));
        assert_eq!(scaled(1, 4000, 1, 20), (1, 20));
    }
}

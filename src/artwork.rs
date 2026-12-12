// Shared by the build-time icon generator and the in-memory previews.
pub const EDGE: usize = 144;
pub struct Thumbnail {
    pub rgba: Vec<u8>,
    pub orientation: u16,
}
impl Thumbnail {
    fn sample(&self, x: f32, y: f32) -> u32 {
        let (x, y) = match self.orientation {
            2 => (1. - x, y),
            3 => (1. - x, 1. - y),
            4 => (x, 1. - y),
            5 => (y, x),
            6 => (y, 1. - x),
            7 => (1. - y, 1. - x),
            8 => (1. - y, x),
            _ => (x, y),
        };
        let idx = |v: f32| ((v * EDGE as f32) as usize).min(EDGE - 1);
        let at = (idx(y) * EDGE + idx(x)) * 4;
        let p = &self.rgba[at..at + 4];
        let a = u32::from(p[3]);
        let ch = |n: usize| (u32::from(p[n]) * a + 255 * (255 - a) + 127) / 255;
        ch(0) << 16 | ch(1) << 8 | ch(2)
    }
}
fn rounded(x: f32, y: f32, r: [f32; 4], radius: f32) -> bool {
    let dx = (r[0] + radius - x).max(x - r[2] + radius).max(0.);
    let dy = (r[1] + radius - y).max(y - r[3] + radius).max(0.);
    dx * dx + dy * dy <= radius * radius
}
fn gradient(a: u32, b: u32, t: f32) -> u32 {
    let f = |i: u32| {
        (((a >> i) & 255) as f32
            + (((b >> i) & 255) as f32 - ((a >> i) & 255) as f32) * t.clamp(0., 1.)) as u32
    };
    f(16) << 16 | f(8) << 8 | f(0)
}
fn artwork(x: f32, y: f32, folder: bool, frames: &[Thumbnail]) -> Option<u32> {
    let mut color = None;
    if folder
        && (rounded(x, y, [4., 13., 43., 55.], 8.)
            || rounded(x, y, [4., 23., 94., 89.], 9.)
            || ((35.0..55.).contains(&x) && y > x - 24. && y < 45.))
    {
        color = Some(gradient(0xffbf47, 0xe87b15, y / 62.));
    }
    let a = x - 55.;
    let b = y - 48.;
    let (u, v) = if folder {
        (a * 0.986 + b * 0.167 + 50., b * 0.986 - a * 0.167 + 50.)
    } else {
        (x, y)
    };
    if !folder
        && rounded(
            x + 0.12 * (y - 50.),
            y - 0.12 * (x - 50.),
            [3., 12., 84., 81.],
            9.,
        )
    {
        color = Some(0x71cdc0);
        let back_x = x + 0.12 * (y - 50.);
        let back_y = y - 0.12 * (x - 50.);
        if let Some(second) = frames.get(1) {
            if rounded(back_x, back_y, [6., 15., 81., 78.], 6.) {
                color = Some(second.sample((back_x - 6.) / 75., (back_y - 9.) / 75.));
            }
        }
    }
    let (u, v) = if folder { (u, v) } else { (u - 4., v - 9.) };
    if rounded(u, v, [10., 14., 90., 81.], 8.) {
        color = Some(0xffffff);
    }
    if rounded(u, v, [15., 19., 85., 76.], 4.) {
        if let Some(first) = frames.first() {
            let center = if folder { 35. } else { 47.5 };
            color = Some(first.sample((u - 15.) / 70., (v - center) / 70. + 0.5));
        } else {
            let mut sky = gradient(0x2488b6, 0xc0f3e8, (v - 17.) / 50.);
            if (u - 66.).powi(2) + (v - 34.).powi(2) < 60. {
                sky = 0xffdb77
            }
            if v > 43. + (u - 33.).abs() * 0.78 {
                sky = 0x5cd1b3;
            }
            if v > 47. + (u - 67.).abs() * 0.68 {
                sky = 0x0c806e;
            }
            if v > 54. + (u - 18.).abs() * 0.52 {
                sky = 0x0b5b61;
            }
            color = Some(sky);
        }
    }
    if folder {
        let u = x + (y - 90.) * 0.105;
        if rounded(u, y, [4., 55., 94., 91.], 8.)
            || rounded(u, y, [4., 48., 40., 70.], 7.)
            || ((33.0..54.).contains(&u) && y > u * 0.65 + 25. && y < 75.)
        {
            color = Some(gradient(
                0xffdf71,
                0xffa429,
                (y - 46.) / 47. + (x - 60.) / 350.,
            ));
        }
    }
    color
}
pub fn pixels(size: usize, folder: bool, frames: &[Thumbnail]) -> Vec<u8> {
    let mut bytes = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let mut sums = [0u32; 3];
            let mut alpha = 0;
            for i in 0..4 {
                for j in 0..4 {
                    let pos = |n: usize, d: usize| {
                        (n as f32 + (d as f32 + 0.5) / 4.) * 100. / size as f32
                    };
                    if let Some(c) = artwork(pos(x, i), pos(y, j), folder, frames) {
                        for (n, s) in sums.iter_mut().enumerate() {
                            *s += (c >> (16 - 8 * n)) & 255;
                        }
                        alpha += 1;
                    }
                }
            }
            for c in sums {
                bytes.push((c / alpha.max(1)) as u8);
            }
            bytes.push((alpha * 255 / 16) as u8);
        }
    }
    bytes
}

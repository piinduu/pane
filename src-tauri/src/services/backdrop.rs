//! The glass behind a bar: the part of the wallpaper the bar covers, blurred, as an image
//! the page can draw. Windows only blurs other windows through DWM, which some machines leave
//! opaque, but nothing but the wallpaper is ever behind a bar that reserves its space.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use ts_rs::TS;
use windows::Win32::Foundation::RECT;

/// Physical pixels per backdrop pixel at 100 % scale. The page stretches the result back to the
/// bar's size, and the blur hides the stretching.
const CELL: f64 = 8.0;
/// Standard deviation of the blur, in backdrop pixels (24 physical pixels at 100 %).
const SIGMA: f64 = 3.0;

pub type Rgb = [f32; 3];

/// How Windows lays the wallpaper out on each monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Placement {
    Center,
    Tile,
    Stretch,
    Fit,
    Fill,
    /// One picture filling the bounding box of every monitor.
    Span,
}

/// Pixels in BGRA order, top row first.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// A wallpaper file: a small copy to sample from and the size Windows lays out.
pub struct Picture {
    pub thumbnail: Image,
    pub width: u32,
    pub height: u32,
}

/// What is painted on one monitor of the desktop.
pub struct Layout<'a> {
    /// `None` when the desktop is a solid colour or the file could not be read.
    pub picture: Option<&'a Picture>,
    pub placement: Placement,
    pub background: Rgb,
    pub monitor: RECT,
    /// Bounding box of every monitor.
    pub desktop: RECT,
}

/// Where the whole picture lands on screen, in physical pixels.
#[derive(Debug, PartialEq)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

pub struct Backdrop {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<Rgb>,
}

/// The blurred wallpaper behind `bar`, a rectangle in physical screen pixels.
pub fn render(layout: &Layout, bar: RECT, scale: f64) -> Backdrop {
    let cell = (CELL * scale).max(1.0);
    let width = cells(bar.right - bar.left, cell);
    let height = cells(bar.bottom - bar.top, cell);
    // Real glass also takes colour from just outside its edge, but past the edge of the screen
    // there is nothing to take it from.
    let reach = (3.0 * SIGMA).ceil() as usize;
    let outside = |room: i32| (f64::from(room.max(0)) / cell).floor() as usize;
    let left = outside(bar.left - layout.monitor.left).min(reach);
    let right = outside(layout.monitor.right - bar.right).min(reach);
    let above = outside(bar.top - layout.monitor.top).min(reach);
    let below = outside(layout.monitor.bottom - bar.bottom).min(reach);
    let columns = left + width + right;
    let rows = above + height + below;

    let mut pixels = Vec::with_capacity(columns * rows);
    for row in 0..rows {
        for column in 0..columns {
            let x = f64::from(bar.left) + (column as f64 - left as f64 + 0.5) * cell;
            let y = f64::from(bar.top) + (row as f64 - above as f64 + 0.5) * cell;
            pixels.push(layout.color_at(x, y));
        }
    }
    let blurred = blur(&pixels, columns, SIGMA);
    let pixels = blurred
        .chunks(columns.max(1))
        .skip(above)
        .take(height)
        .flat_map(|row| &row[left..left + width])
        .copied()
        .collect();
    Backdrop {
        width,
        height,
        pixels,
    }
}

/// What the page draws behind a bar.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct BackdropImage {
    /// The blurred strip as a data URL.
    pub url: String,
    pub tone: Tone,
}

/// Whether the strip is light or dark overall, so the bar can pick a tint and text colour
/// that read well on it instead of following the Windows theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Tone {
    Light,
    Dark,
}

/// Relative luminance above which black text has more contrast than white (WCAG).
const LIGHT_LUMINANCE: f32 = 0.179;

impl Backdrop {
    pub fn to_image(&self) -> BackdropImage {
        BackdropImage {
            url: format!("data:image/bmp;base64,{}", STANDARD.encode(self.to_bmp())),
            tone: self.tone(),
        }
    }

    fn tone(&self) -> Tone {
        if self.pixels.is_empty() {
            return Tone::Dark;
        }
        let total: f32 = self.pixels.iter().map(|p| luminance(*p)).sum();
        if total / self.pixels.len() as f32 > LIGHT_LUMINANCE {
            Tone::Light
        } else {
            Tone::Dark
        }
    }

    // BMP needs no compressor and is a few KB at this size.
    fn to_bmp(&self) -> Vec<u8> {
        const HEADERS: u32 = 14 + 40;
        let size = HEADERS + self.pixels.len() as u32 * 4;
        let mut bytes = Vec::with_capacity(size as usize);
        bytes.extend(b"BM");
        bytes.extend(size.to_le_bytes());
        bytes.extend([0; 4]);
        bytes.extend(HEADERS.to_le_bytes());
        bytes.extend(40u32.to_le_bytes());
        bytes.extend((self.width as i32).to_le_bytes());
        // A negative height stores the top row first.
        bytes.extend((-(self.height as i32)).to_le_bytes());
        bytes.extend(1u16.to_le_bytes());
        bytes.extend(32u16.to_le_bytes());
        // Uncompressed, no palette, default resolution.
        bytes.extend([0; 24]);
        for [r, g, b] in &self.pixels {
            bytes.extend([byte(*b), byte(*g), byte(*r), 255]);
        }
        bytes
    }
}

impl Layout<'_> {
    fn color_at(&self, x: f64, y: f64) -> Rgb {
        let Some(picture) = self.picture.filter(|p| p.width > 0 && p.height > 0) else {
            return self.background;
        };
        let (width, height) = (f64::from(picture.width), f64::from(picture.height));

        let (u, v) = if self.placement == Placement::Tile {
            (
                (x - f64::from(self.monitor.left)).rem_euclid(width),
                (y - f64::from(self.monitor.top)).rem_euclid(height),
            )
        } else {
            let area = place(self.placement, self.monitor, self.desktop, width, height);
            let u = (x - area.x) / area.width * width;
            let v = (y - area.y) / area.height * height;
            if !(0.0..width).contains(&u) || !(0.0..height).contains(&v) {
                return self.background;
            }
            (u, v)
        };
        picture.thumbnail.sample(u / width, v / height)
    }
}

fn place(placement: Placement, monitor: RECT, desktop: RECT, width: f64, height: f64) -> Area {
    let target = if placement == Placement::Span {
        desktop
    } else {
        monitor
    };
    let x = f64::from(target.left);
    let y = f64::from(target.top);
    let target_width = f64::from(target.right - target.left);
    let target_height = f64::from(target.bottom - target.top);

    let scale = match placement {
        Placement::Stretch => {
            return Area {
                x,
                y,
                width: target_width,
                height: target_height,
            };
        }
        Placement::Center | Placement::Tile => 1.0,
        Placement::Fit => (target_width / width).min(target_height / height),
        Placement::Fill | Placement::Span => (target_width / width).max(target_height / height),
    };
    let (width, height) = (width * scale, height * scale);
    Area {
        x: x + (target_width - width) / 2.0,
        y: y + (target_height - height) / 2.0,
        width,
        height,
    }
}

impl Image {
    /// Bilinear sample at `u`, `v` in 0..1.
    fn sample(&self, u: f64, v: f64) -> Rgb {
        if self.width == 0 || self.height == 0 {
            return [0.0; 3];
        }
        let last_x = f64::from(self.width - 1);
        let last_y = f64::from(self.height - 1);
        let x = (u * f64::from(self.width) - 0.5).clamp(0.0, last_x);
        let y = (v * f64::from(self.height) - 0.5).clamp(0.0, last_y);
        let (x0, y0) = (x.floor(), y.floor());
        let (x1, y1) = ((x0 + 1.0).min(last_x), (y0 + 1.0).min(last_y));
        let (fx, fy) = ((x - x0) as f32, (y - y0) as f32);

        let top = mix(self.pixel(x0, y0), self.pixel(x1, y0), fx);
        let bottom = mix(self.pixel(x0, y1), self.pixel(x1, y1), fx);
        mix(top, bottom, fy)
    }

    fn pixel(&self, x: f64, y: f64) -> Rgb {
        let i = (y as usize * self.width as usize + x as usize) * 4;
        let p = &self.pixels[i..i + 4];
        [f32::from(p[2]), f32::from(p[1]), f32::from(p[0])]
    }
}

/// WCAG relative luminance of an sRGB colour with channels in 0..255.
fn luminance(color: Rgb) -> f32 {
    let [r, g, b] = color.map(|c| {
        let c = c / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

/// Gaussian blur, one pass per axis, repeating the edge pixels outwards.
pub(super) fn blur(pixels: &[Rgb], width: usize, sigma: f64) -> Vec<Rgb> {
    if width == 0 {
        return Vec::new();
    }
    let height = pixels.len() / width;
    let kernel = kernel(sigma);
    let radius = (kernel.len() / 2) as isize;
    let clamp = |n: usize, offset: usize, len: usize| {
        (n as isize + offset as isize - radius).clamp(0, len as isize - 1) as usize
    };

    let mut rows = vec![[0.0; 3]; pixels.len()];
    let mut out = vec![[0.0; 3]; pixels.len()];
    for y in 0..height {
        for x in 0..width {
            rows[y * width + x] = weigh(&kernel, |k| pixels[y * width + clamp(x, k, width)]);
        }
    }
    for y in 0..height {
        for x in 0..width {
            out[y * width + x] = weigh(&kernel, |k| rows[clamp(y, k, height) * width + x]);
        }
    }
    out
}

fn weigh(kernel: &[f32], pixel: impl Fn(usize) -> Rgb) -> Rgb {
    let mut sum = [0.0; 3];
    for (k, weight) in kernel.iter().enumerate() {
        let color = pixel(k);
        for (total, value) in sum.iter_mut().zip(color) {
            *total += value * weight;
        }
    }
    sum
}

fn kernel(sigma: f64) -> Vec<f32> {
    let radius = (3.0 * sigma).ceil() as i32;
    let weights: Vec<f64> = (-radius..=radius)
        .map(|i| (-f64::from(i * i) / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f64 = weights.iter().sum();
    weights.iter().map(|w| (w / total) as f32).collect()
}

fn cells(length: i32, cell: f64) -> usize {
    (f64::from(length.max(0)) / cell).ceil() as usize
}

fn byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Rgb = [255.0, 0.0, 0.0];
    const BLUE: Rgb = [0.0, 0.0, 255.0];

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }

    fn solid(width: u32, height: u32, [r, g, b]: Rgb) -> Picture {
        let pixel = [b as u8, g as u8, r as u8, 255];
        Picture {
            thumbnail: Image {
                width: 4,
                height: 4,
                pixels: pixel.repeat(16),
            },
            width,
            height,
        }
    }

    fn layout(picture: Option<&Picture>, placement: Placement, monitor: RECT) -> Layout<'_> {
        Layout {
            picture,
            placement,
            background: BLUE,
            monitor,
            desktop: monitor,
        }
    }

    #[test]
    fn fill_covers_the_monitor_and_crops_the_overflow() {
        let area = place(
            Placement::Fill,
            rect(0, 0, 1920, 1080),
            rect(0, 0, 1920, 1080),
            1000.0,
            1000.0,
        );

        assert_eq!(
            area,
            Area {
                x: 0.0,
                y: -420.0,
                width: 1920.0,
                height: 1920.0
            }
        );
    }

    #[test]
    fn fit_shows_the_whole_picture_centered() {
        let area = place(
            Placement::Fit,
            rect(0, 0, 1920, 1080),
            rect(0, 0, 1920, 1080),
            1000.0,
            1000.0,
        );

        assert_eq!(
            area,
            Area {
                x: 420.0,
                y: 0.0,
                width: 1080.0,
                height: 1080.0
            }
        );
    }

    #[test]
    fn center_keeps_the_native_size_on_a_secondary_monitor() {
        let monitor = rect(-1920, 0, 0, 1080);

        let area = place(Placement::Center, monitor, monitor, 100.0, 100.0);

        assert_eq!(
            area,
            Area {
                x: -1010.0,
                y: 490.0,
                width: 100.0,
                height: 100.0
            }
        );
    }

    #[test]
    fn stretch_matches_the_monitor() {
        let monitor = rect(1920, 0, 4480, 1440);

        let area = place(Placement::Stretch, monitor, monitor, 100.0, 50.0);

        assert_eq!(
            area,
            Area {
                x: 1920.0,
                y: 0.0,
                width: 2560.0,
                height: 1440.0
            }
        );
    }

    #[test]
    fn span_fills_every_monitor_at_once() {
        let area = place(
            Placement::Span,
            rect(0, 0, 1920, 1080),
            rect(-1920, 0, 1920, 1080),
            3840.0,
            1080.0,
        );

        assert_eq!(
            area,
            Area {
                x: -1920.0,
                y: 0.0,
                width: 3840.0,
                height: 1080.0
            }
        );
    }

    #[test]
    fn outside_the_picture_is_the_background_color() {
        let picture = solid(1000, 1000, RED);
        let layout = layout(Some(&picture), Placement::Fit, rect(0, 0, 1920, 1080));

        assert_eq!(layout.color_at(100.0, 10.0), BLUE);
        assert_eq!(layout.color_at(960.0, 10.0), RED);
    }

    #[test]
    fn tile_repeats_from_the_monitor_origin() {
        let mut picture = solid(10, 10, RED);
        // Left half red, right half blue.
        picture.thumbnail = Image {
            width: 2,
            height: 1,
            pixels: vec![0, 0, 255, 255, 255, 0, 0, 255],
        };
        let layout = layout(Some(&picture), Placement::Tile, rect(-100, 0, 0, 100));

        assert_eq!(layout.color_at(-99.0, 1.0), RED);
        assert_eq!(layout.color_at(-89.0, 1.0), RED);
        assert_eq!(layout.color_at(-81.0, 1.0), BLUE);
    }

    #[test]
    fn without_a_picture_the_bar_is_the_background_color() {
        let layout = layout(None, Placement::Fill, rect(0, 0, 1920, 1080));

        let backdrop = render(&layout, rect(0, 0, 1920, 32), 1.0);

        assert_eq!((backdrop.width, backdrop.height), (240, 4));
        assert!(backdrop.pixels.iter().all(|p| close(*p, BLUE)));
    }

    #[test]
    fn a_bar_at_the_bottom_takes_colour_from_above_and_never_from_off_screen() {
        // Red down to y = 960 and green below, stretched over a 1000 x 1000 monitor. Off the
        // screen is the blue background.
        let mut picture = solid(1000, 1000, RED);
        picture.thumbnail = Image {
            width: 1,
            height: 100,
            pixels: (0..100)
                .flat_map(|row| {
                    if row < 96 {
                        [0, 0, 255, 255]
                    } else {
                        [0, 255, 0, 255]
                    }
                })
                .collect(),
        };
        let layout = layout(Some(&picture), Placement::Stretch, rect(0, 0, 1000, 1000));

        let backdrop = render(&layout, rect(400, 960, 600, 1000), 1.0);

        let row = |y: usize| &backdrop.pixels[y * backdrop.width..(y + 1) * backdrop.width];
        let top = row(0)[backdrop.width / 2];
        let bottom = row(backdrop.height - 1)[backdrop.width / 2];
        assert!(
            top[0] > bottom[0],
            "the red above should bleed into the top"
        );
        assert!(bottom[1] > 200.0, "the bottom keeps the green behind it");
        assert!(
            backdrop.pixels.iter().all(|p| p[2] < 1.0),
            "no blue from off screen"
        );
    }

    #[test]
    fn backdrop_cells_scale_with_dpi() {
        let layout = layout(None, Placement::Fill, rect(0, 0, 2400, 1350));

        let backdrop = render(&layout, rect(0, 0, 2400, 40), 1.25);

        assert_eq!((backdrop.width, backdrop.height), (240, 4));
    }

    #[test]
    fn blur_keeps_a_flat_color() {
        let pixels = vec![RED; 20 * 5];

        let blurred = blur(&pixels, 20, SIGMA);

        assert!(blurred.iter().all(|p| close(*p, RED)));
    }

    #[test]
    fn blur_spreads_a_bright_pixel_evenly() {
        let mut pixels = vec![[0.0; 3]; 21 * 21];
        pixels[10 * 21 + 10] = [255.0; 3];

        let blurred = blur(&pixels, 21, SIGMA);

        let at = |x: usize, y: usize| blurred[y * 21 + x][0];
        assert!(at(10, 10) < 255.0);
        assert!((at(8, 10) - at(12, 10)).abs() < 1e-3);
        assert!((at(10, 8) - at(8, 10)).abs() < 1e-3);
        let total: f32 = blurred.iter().map(|p| p[0]).sum();
        assert!((total - 255.0).abs() < 0.5);
    }

    #[test]
    fn bmp_is_top_down_bgra() {
        let backdrop = Backdrop {
            width: 2,
            height: 1,
            pixels: vec![RED, BLUE],
        };

        let bmp = backdrop.to_bmp();

        assert_eq!(&bmp[..2], b"BM");
        assert_eq!(
            u32::from_le_bytes(bmp[2..6].try_into().unwrap()) as usize,
            bmp.len()
        );
        assert_eq!(i32::from_le_bytes(bmp[22..26].try_into().unwrap()), -1);
        assert_eq!(&bmp[54..], &[0, 0, 255, 255, 255, 0, 0, 255]);
    }

    fn strip(color: Rgb) -> Backdrop {
        Backdrop {
            width: 4,
            height: 1,
            pixels: vec![color; 4],
        }
    }

    #[test]
    fn white_and_pale_strips_are_light() {
        assert_eq!(strip([255.0; 3]).tone(), Tone::Light);
        assert_eq!(strip([200.0, 210.0, 220.0]).tone(), Tone::Light);
    }

    #[test]
    fn black_and_deep_strips_are_dark() {
        assert_eq!(strip([0.0; 3]).tone(), Tone::Dark);
        assert_eq!(strip([20.0, 40.0, 90.0]).tone(), Tone::Dark);
    }

    #[test]
    fn mid_grey_is_light_because_black_text_reads_better_on_it() {
        assert_eq!(strip([128.0; 3]).tone(), Tone::Light);
    }

    fn close(a: Rgb, b: Rgb) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.5)
    }
}

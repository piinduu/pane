//! The cover of what is playing, ready for the page: a copy small enough to send, its colours
//! blurred to fill the flyout behind it, and an accent colour that reads on that blur.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Serialize;
use ts_rs::TS;
use windows::Storage::Streams::IRandomAccessStream;
use windows::Win32::Foundation::{E_OUTOFMEMORY, E_POINTER};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppBGRA, IWICBitmapFrameDecode, IWICFormatConverter, IWICImagingFactory,
    IWICPalette, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant,
    WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::StructuredStorage::IPropertyBag2;
use windows::Win32::System::Com::{
    CLSCTX_ALL, CoCreateInstance, IStream, STREAM_SEEK_END, STREAM_SEEK_SET,
};
use windows::Win32::System::WinRT::CreateStreamOverRandomAccessStream;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Error, GUID, Result};

use super::backdrop::{self, Backdrop, BackdropImage, Rgb, Tone};

/// Shortest side of the cover sent to the page. The flyout shows it at 64 logical pixels, so it
/// stays sharp up to 300 % scale.
const COVER_SIDE: u32 = 192;
/// Side of the copy the flyout's background is made from. Blurred and stretched to the whole
/// flyout, nothing finer would show.
const BACKDROP_SIDE: u32 = 24;
const BACKDROP_SIGMA: f64 = 2.0;

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Artwork {
    /// The cover as a JPEG data URL.
    pub url: String,
    /// The cover blurred, to draw behind the flyout.
    pub backdrop: BackdropImage,
    /// CSS colour that reads on `backdrop`.
    pub accent: String,
}

/// Reads a cover from the stream an app published it in. Needs COM on the calling thread.
pub fn read(stream: &IRandomAccessStream) -> Result<Artwork> {
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL) }?;
    let stream: IStream = unsafe { CreateStreamOverRandomAccessStream(stream) }?;
    let frame = unsafe {
        factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?
            .GetFrame(0)
    }?;
    let (mut width, mut height) = (0, 0);
    unsafe { frame.GetSize(&mut width, &mut height) }?;

    let (cover_width, cover_height) = cover_size(width, height);
    let cover = scaled(
        &factory,
        &frame,
        cover_width,
        cover_height,
        &GUID_WICPixelFormat24bppBGR,
    )?;
    let jpeg = encode_jpeg(&factory, &cover, cover_width, cover_height)?;

    let small = scaled(
        &factory,
        &frame,
        BACKDROP_SIDE,
        BACKDROP_SIDE,
        &GUID_WICPixelFormat32bppBGRA,
    )?;
    let mut bgra = vec![0; (BACKDROP_SIDE * BACKDROP_SIDE * 4) as usize];
    unsafe { small.CopyPixels(std::ptr::null(), BACKDROP_SIDE * 4, &mut bgra) }?;
    let pixels: Vec<Rgb> = bgra
        .chunks_exact(4)
        .map(|p| [f32::from(p[2]), f32::from(p[1]), f32::from(p[0])])
        .collect();

    let side = BACKDROP_SIDE as usize;
    let backdrop = Backdrop {
        width: side,
        height: side,
        pixels: backdrop::blur(&pixels, side, BACKDROP_SIGMA),
    }
    .to_image();
    let accent = css(accent(&pixels, backdrop.tone));

    Ok(Artwork {
        url: format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)),
        backdrop,
        accent,
    })
}

fn scaled(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
    width: u32,
    height: u32,
    format: &GUID,
) -> Result<IWICFormatConverter> {
    unsafe {
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(frame, width, height, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            format,
            WICBitmapDitherTypeNone,
            None::<&IWICPalette>,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        Ok(converter)
    }
}

// A JPEG of the cover is a tenth of a BMP, and the cover travels with every change of state.
fn encode_jpeg(
    factory: &IWICImagingFactory,
    source: &IWICFormatConverter,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    unsafe {
        let stream = SHCreateMemStream(None).ok_or_else(|| Error::from(E_OUTOFMEMORY))?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| Error::from(E_POINTER))?;
        frame.Initialize(None::<&IPropertyBag2>)?;
        frame.SetSize(width, height)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;

        let mut length = 0;
        stream.Seek(0, STREAM_SEEK_END, Some(&mut length))?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut bytes = vec![0; length as usize];
        let mut read = 0;
        stream
            .Read(
                bytes.as_mut_ptr().cast(),
                bytes.len() as u32,
                Some(&mut read),
            )
            .ok()?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

/// Shrinks the cover until its shortest side is [`COVER_SIDE`]. The page crops it to a square,
/// so a wide video thumbnail keeps the detail of its middle.
fn cover_size(width: u32, height: u32) -> (u32, u32) {
    let shortest = width.min(height);
    if shortest <= COVER_SIDE {
        return (width.max(1), height.max(1));
    }
    let scale = f64::from(COVER_SIDE) / f64::from(shortest);
    let shrink = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    (shrink(width), shrink(height))
}

/// The most vivid colour of the cover, made light enough to read on a dark blur of it or dark
/// enough to read on a light one. Grey covers give a neutral grey.
fn accent(pixels: &[Rgb], tone: Tone) -> Rgb {
    let mut sum = [0.0; 3];
    let mut total = 0.0;
    for pixel in pixels {
        let max = pixel.iter().copied().fold(0.0, f32::max);
        let min = pixel.iter().copied().fold(255.0, f32::min);
        if max <= 0.0 {
            continue;
        }
        // Saturation times brightness, squared so that a few vivid pixels outweigh a dull mass.
        let vivid = (max - min) / max * (max / 255.0);
        let weight = vivid * vivid;
        for (total, value) in sum.iter_mut().zip(pixel) {
            *total += value * weight;
        }
        total += weight;
    }
    let color = if total > f32::EPSILON {
        sum.map(|c| c / total)
    } else {
        [128.0; 3]
    };

    let [hue, saturation, lightness] = to_hsl(color);
    let lightness = match tone {
        Tone::Dark => lightness.clamp(0.65, 0.8),
        Tone::Light => lightness.clamp(0.25, 0.4),
    };
    from_hsl([hue, saturation, lightness])
}

fn css([r, g, b]: Rgb) -> String {
    let byte = |c: f32| c.round().clamp(0.0, 255.0) as u8;
    format!("rgb({} {} {})", byte(r), byte(g), byte(b))
}

/// Hue, saturation and lightness, each in 0..1.
fn to_hsl(color: Rgb) -> [f32; 3] {
    let [r, g, b] = color.map(|c| c / 255.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.0;
    let delta = max - min;
    if delta <= f32::EPSILON {
        return [0.0, 0.0, lightness];
    }
    let saturation = if lightness > 0.5 {
        delta / (2.0 - max - min)
    } else {
        delta / (max + min)
    };
    let hue = if max == r {
        (g - b) / delta + if g < b { 6.0 } else { 0.0 }
    } else if max == g {
        (b - r) / delta + 2.0
    } else {
        (r - g) / delta + 4.0
    };
    [hue / 6.0, saturation, lightness]
}

fn from_hsl([hue, saturation, lightness]: [f32; 3]) -> Rgb {
    if saturation <= f32::EPSILON {
        return [lightness * 255.0; 3];
    }
    let q = if lightness < 0.5 {
        lightness * (1.0 + saturation)
    } else {
        lightness + saturation - lightness * saturation
    };
    let p = 2.0 * lightness - q;
    let channel = |t: f32| {
        let t = t.rem_euclid(1.0);
        let value = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        value * 255.0
    };
    [
        channel(hue + 1.0 / 3.0),
        channel(hue),
        channel(hue - 1.0 / 3.0),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Rgb, b: Rgb) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1.0)
    }

    #[test]
    fn small_covers_keep_their_size() {
        assert_eq!(cover_size(150, 150), (150, 150));
    }

    #[test]
    fn large_covers_shrink_to_the_shortest_side() {
        assert_eq!(cover_size(640, 640), (192, 192));
        assert_eq!(cover_size(1280, 720), (341, 192));
    }

    #[test]
    fn empty_covers_still_have_a_pixel() {
        assert_eq!(cover_size(0, 0), (1, 1));
    }

    #[test]
    fn hsl_round_trips() {
        for color in [
            [255.0, 0.0, 0.0],
            [30.0, 144.0, 255.0],
            [12.0, 200.0, 90.0],
            [90.0, 90.0, 90.0],
        ] {
            assert!(close(from_hsl(to_hsl(color)), color), "{color:?}");
        }
    }

    #[test]
    fn accent_follows_the_vivid_part_of_the_cover() {
        // Mostly dull grey with a vivid red corner.
        let mut pixels = vec![[100.0, 100.0, 100.0]; 90];
        pixels.extend(vec![[220.0, 20.0, 20.0]; 10]);

        let [r, g, b] = accent(&pixels, Tone::Dark);

        assert!(r > g * 1.5 && r > b * 1.5, "{r} {g} {b}");
    }

    #[test]
    fn accent_reads_on_the_tone_of_the_backdrop() {
        let navy = vec![[10.0, 20.0, 90.0]; 4];

        let [_, _, on_dark] = to_hsl(accent(&navy, Tone::Dark));
        let [_, _, on_light] = to_hsl(accent(&navy, Tone::Light));

        assert!(on_dark >= 0.65 - 1e-3);
        assert!(on_light <= 0.4 + 1e-3);
    }

    #[test]
    fn grey_covers_give_a_neutral_accent() {
        let [r, g, b] = accent(&[[60.0, 60.0, 60.0]; 4], Tone::Dark);

        assert!((r - g).abs() < 1.0 && (g - b).abs() < 1.0);
    }

    #[test]
    fn accent_is_written_as_css() {
        assert_eq!(css([255.0, 127.6, -3.0]), "rgb(255 128 0)");
    }
}

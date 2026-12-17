//! Image encoding with WIC, shared by everything that sends a picture to a page.

use windows::Win32::Foundation::{E_OUTOFMEMORY, E_POINTER};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, IWICBitmapSource, IWICImagingFactory, WICBitmapEncoderNoCache,
};
use windows::Win32::System::Com::StructuredStorage::IPropertyBag2;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, STREAM_SEEK_END, STREAM_SEEK_SET};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{Error, GUID, Result};

/// Needs COM on the calling thread.
pub fn factory() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL) }
}

/// Encodes `source` in `container` (a `GUID_ContainerFormat*`), with its pixels in `format`.
pub fn encode(
    factory: &IWICImagingFactory,
    container: &GUID,
    source: &IWICBitmapSource,
    (width, height): (u32, u32),
    format: &GUID,
) -> Result<Vec<u8>> {
    unsafe {
        let stream = SHCreateMemStream(None).ok_or_else(|| Error::from(E_OUTOFMEMORY))?;
        let encoder = factory.CreateEncoder(container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| Error::from(E_POINTER))?;
        frame.Initialize(None::<&IPropertyBag2>)?;
        frame.SetSize(width, height)?;
        let mut format = *format;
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

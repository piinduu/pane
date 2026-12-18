//! Apps as the Windows shell knows them: found by their Start menu AppID or by a path, with the
//! name and the icon that Explorer shows, and launched the way the Start menu launches them.
//! Everything here needs COM initialised single-threaded on the calling thread.

use std::ffi::c_void;
use std::io;
use std::path::Path;
use std::thread;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use windows::Win32::Foundation::{PROPERTYKEY, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, DeleteObject, GetDC, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ, ReleaseDC,
};
use windows::Win32::Graphics::Imaging::{GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA};
use windows::Win32::Storage::EnhancedStorage::{
    PKEY_AppUserModel_ID, PKEY_FileDescription, PKEY_Link_TargetParsingPath,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Environment::ExpandEnvironmentStringsW;
use windows::Win32::UI::Shell::{
    IShellItem, IShellItem2, IShellItemImageFactory, SEE_MASK_FLAG_NO_UI, SEE_MASK_IDLIST,
    SEE_MASK_NOASYNC, SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SHGetIDListFromObject,
    SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY, SIIGBF, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
    ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{Error, HSTRING, Interface, PCWSTR, Result};

use super::com::{CoString, Com};
use super::imaging;

/// An app found by the shell, ready to give its name and icon or to be launched.
pub struct App(IShellItem);

impl App {
    /// `app` is an AppID from the Start menu (what `Get-StartApps` lists) or the path to a
    /// program, a shortcut or any other file or folder. Paths may use environment variables.
    pub fn find(app: &str) -> Result<Self> {
        // Every app in the Start menu lives in this virtual folder, packaged or not, and its
        // item there has the name and icon the Start menu shows.
        let in_apps_folder = HSTRING::from(format!(r"shell:AppsFolder\{app}"));
        let item = unsafe { SHCreateItemFromParsingName(&in_apps_folder, None) }.or_else(
            |error: Error| {
                let path = HSTRING::from(expand_environment(app));
                // The first error says more: most entries are meant to be AppIDs.
                unsafe { SHCreateItemFromParsingName(&path, None) }.map_err(|_| error)
            },
        )?;
        Ok(Self(item))
    }

    pub fn name(&self) -> Result<String> {
        let name = CoString(unsafe { self.0.GetDisplayName(SIGDN_NORMALDISPLAY) }?);
        Ok(without_exe(&name.text()).to_owned())
    }

    /// What a program says it is (`Visual Studio Code` for `Code.exe`), which makes a better
    /// name than its file. `None` for anything else.
    pub fn description(&self) -> Option<String> {
        self.property(&PKEY_FileDescription)
    }

    /// The AppUserModelID that Windows groups the app's windows by, if it has one.
    pub fn app_id(&self) -> Option<String> {
        self.property(&PKEY_AppUserModel_ID)
    }

    /// The program the app runs: what a Start menu entry or a shortcut points to, or the file
    /// itself. Not necessarily a program: an entry can point to a folder or to a shell location.
    pub fn program(&self) -> Option<String> {
        self.property(&PKEY_Link_TargetParsingPath).or_else(|| {
            CoString(unsafe { self.0.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?).non_empty()
        })
    }

    fn property(&self, key: &PROPERTYKEY) -> Option<String> {
        let item: IShellItem2 = self.0.cast().ok()?;
        CoString(unsafe { item.GetString(key) }.ok()?).non_empty()
    }

    /// The icon as a PNG data URL, `side` pixels square.
    pub fn icon(&self, side: u32) -> Result<String> {
        image(&self.0, side, SIIGBF_ICONONLY)
    }

    /// Opens the app as a double click in Explorer would. Waits until the shell has started it,
    /// so the calling thread may end right after.
    pub fn launch(&self) -> Result<()> {
        let list = unsafe { SHGetIDListFromObject(&self.0) }?;
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_IDLIST | SEE_MASK_NOASYNC,
            lpIDList: list as *mut c_void,
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let result = unsafe { ShellExecuteExW(&mut info) };
        unsafe { CoTaskMemFree(Some(list as *const c_void)) };
        result
    }
}

/// Runs `work` on a short thread of its own with COM set up for the shell, so a slow start, an
/// error dialog from the shell or a window that stopped responding holds nothing up.
pub fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> io::Result<()> {
    thread::Builder::new()
        .name(name.into())
        .spawn(move || match Com::init_single_threaded() {
            Ok(_com) => work(),
            Err(error) => eprintln!("the shell cannot be used: {error}"),
        })
        .map(drop)
}

/// Opens a URI with what Windows registers for its scheme, such as Settings for `ms-settings:`.
/// Waits until the shell has handed it over, so the calling thread may end right after. Shows
/// no dialog of its own if nothing opens the scheme.
pub fn open_uri(uri: &str) -> Result<()> {
    let uri = HSTRING::from(uri);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpFile: PCWSTR(uri.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
}

/// The file at `path` as a PNG data URL that fits in `side` pixels: a picture as itself, and a
/// program, a shortcut or an `.ico` as its icon.
pub fn picture(path: &Path, side: u32) -> Result<String> {
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None) }?;
    // Only a thumbnail for a picture: without one, the shell would give the icon of its file type
    // instead of failing.
    let flags = if is_picture(path) {
        SIIGBF_THUMBNAILONLY
    } else {
        SIIGBF_ICONONLY
    };
    image(&item, side, flags)
}

fn is_picture(path: &Path) -> bool {
    const PICTURES: [&str; 7] = ["png", "jpg", "jpeg", "bmp", "gif", "webp", "tif"];
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            PICTURES
                .iter()
                .any(|picture| extension.eq_ignore_ascii_case(picture))
        })
}

fn image(item: &IShellItem, side: u32, flags: SIIGBF) -> Result<String> {
    let factory: IShellItemImageFactory = item.cast()?;
    let size = SIZE {
        cx: side as i32,
        cy: side as i32,
    };
    let bitmap = unsafe { factory.GetImage(size, flags) }?;
    let pixels = read_pixels(bitmap);
    let _ = unsafe { DeleteObject(HGDIOBJ(bitmap.0)) };
    let (width, height, mut pixels) = pixels?;
    straighten_alpha(&mut pixels);

    let factory = imaging::factory()?;
    let source = unsafe {
        factory.CreateBitmapFromMemory(
            width,
            height,
            &GUID_WICPixelFormat32bppBGRA,
            width * 4,
            &pixels,
        )
    }?;
    let png = imaging::encode(
        &factory,
        &GUID_ContainerFormatPng,
        &source,
        (width, height),
        &GUID_WICPixelFormat32bppBGRA,
    )?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

pub fn expand_environment(text: &str) -> String {
    let source = HSTRING::from(text);
    let length = unsafe { ExpandEnvironmentStringsW(&source, None) };
    let mut expanded = vec![0; length as usize];
    let written = unsafe { ExpandEnvironmentStringsW(&source, Some(&mut expanded)) };
    if written == 0 || written > length {
        return text.to_owned();
    }
    // `written` counts the terminating null.
    String::from_utf16_lossy(&expanded[..written as usize - 1])
}

/// Explorer shows `Code.exe` for a program when file extensions are visible, which is no name
/// for an app.
fn without_exe(name: &str) -> &str {
    match name.len().checked_sub(4) {
        Some(stem) if name.is_char_boundary(stem) && name[stem..].eq_ignore_ascii_case(".exe") => {
            &name[..stem]
        }
        _ => name,
    }
}

/// Width, height and BGRA pixels, top row first.
fn read_pixels(bitmap: HBITMAP) -> Result<(u32, u32, Vec<u8>)> {
    let mut header = BITMAP::default();
    let read = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            size_of::<BITMAP>() as i32,
            Some((&raw mut header).cast()),
        )
    };
    if read == 0 || header.bmWidth <= 0 || header.bmHeight <= 0 {
        return Err(Error::from_thread());
    }
    let (width, height) = (header.bmWidth as u32, header.bmHeight as u32);

    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            // Negative for top-down rows, which is what WIC expects.
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    let screen = unsafe { GetDC(None) };
    let lines = unsafe {
        GetDIBits(
            screen,
            bitmap,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    unsafe { ReleaseDC(None, screen) };
    if lines != height as i32 {
        return Err(Error::from_thread());
    }
    Ok((width, height, pixels))
}

/// Leaves BGRA pixels with straight alpha, which is what a PNG stores. The shell hands most icons
/// over premultiplied and some not, without saying which: in a premultiplied one no colour
/// channel can be above its alpha. Old icons with no alpha at all come as fully transparent.
fn straighten_alpha(pixels: &mut [u8]) {
    if pixels.chunks_exact(4).all(|p| p[3] == 0) {
        pixels.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        return;
    }
    let premultiplied = pixels
        .chunks_exact(4)
        .all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]);
    if !premultiplied {
        return;
    }
    for pixel in pixels.chunks_exact_mut(4) {
        let alpha = u32::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = ((u32::from(*channel) * 255 + alpha / 2) / alpha) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_told_from_programs_by_extension() {
        assert!(is_picture(Path::new(r"C:\icons\spotify.PNG")));
        assert!(is_picture(Path::new("photo.jpeg")));
        assert!(!is_picture(Path::new(r"C:\Windows\notepad.exe")));
        assert!(!is_picture(Path::new("app.ico")));
        assert!(!is_picture(Path::new("no-extension")));
    }

    #[test]
    fn program_names_lose_the_exe_extension() {
        assert_eq!(without_exe("Code.exe"), "Code");
        assert_eq!(without_exe("SETUP.EXE"), "SETUP");
    }

    #[test]
    fn other_names_stay_as_they_are() {
        assert_eq!(without_exe("Microsoft Edge"), "Microsoft Edge");
        assert_eq!(without_exe("notes.txt"), "notes.txt");
        assert_eq!(without_exe("exe"), "exe");
        assert_eq!(without_exe("Café"), "Café");
    }

    #[test]
    fn premultiplied_pixels_get_their_colour_back() {
        // Pure red at half opacity, premultiplied.
        let mut pixels = vec![0, 0, 128, 128, 0, 0, 255, 255];

        straighten_alpha(&mut pixels);

        assert_eq!(pixels, [0, 0, 255, 128, 0, 0, 255, 255]);
    }

    #[test]
    fn straight_pixels_are_left_alone() {
        // A channel above its alpha: this icon cannot be premultiplied.
        let mut pixels = vec![200, 10, 10, 128, 0, 0, 0, 0];
        let before = pixels.clone();

        straighten_alpha(&mut pixels);

        assert_eq!(pixels, before);
    }

    #[test]
    fn icons_without_alpha_become_opaque() {
        let mut pixels = vec![10, 20, 30, 0, 40, 50, 60, 0];

        straighten_alpha(&mut pixels);

        assert_eq!(pixels, [10, 20, 30, 255, 40, 50, 60, 255]);
    }

    #[test]
    fn environment_variables_are_expanded() {
        let windir = std::env::var("windir").unwrap();

        assert_eq!(
            expand_environment(r"%windir%\notepad.exe"),
            format!(r"{windir}\notepad.exe")
        );
    }
}

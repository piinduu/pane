//! What any top-level window says about itself, for code that looks at other apps' windows.

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClassNameW, GetWindowPlacement, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, WINDOWPLACEMENT,
};

/// Whether DWM hides the window although it is visible: it is on another virtual desktop, or it
/// is a Store app that is suspended or closing.
pub fn is_cloaked(window: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let result = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    result.is_ok() && cloaked != 0
}

pub fn class_name(window: HWND) -> String {
    // Longer class names are cut off, which is fine: none of the ones we look for is that long.
    let mut buffer = [0u16; 64];
    let len = unsafe { GetClassNameW(window, &mut buffer) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

/// The id of the process that owns the window, or 0 if the window is gone.
pub fn process_of(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    process
}

pub fn title(window: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(window) }.max(0) as usize;
    let mut buffer = vec![0u16; len + 1];
    let copied = unsafe { GetWindowTextW(window, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..copied])
}

/// Width and height of what the window shows on screen, without the invisible borders Windows
/// adds for resizing. A minimized window gives the size it will be restored to.
pub fn visible_size(window: HWND) -> Option<(i32, i32)> {
    let rect = if unsafe { IsIconic(window) }.as_bool() {
        let mut placement = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        unsafe { GetWindowPlacement(window, &mut placement) }.ok()?;
        placement.rcNormalPosition
    } else {
        visible_rect(window)?
    };
    Some((rect.right - rect.left, rect.bottom - rect.top))
}

/// The window's rect on screen without its invisible resize borders.
pub fn visible_rect(window: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut rect as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()?;
    Some(rect)
}

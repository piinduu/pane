use tauri::{State, WebviewWindow};

use crate::desktop::Backdrops;
use crate::services::backdrop::BackdropImage;
use crate::services::system;

/// The blurred wallpaper behind the calling window, once it has been painted.
#[tauri::command]
pub fn backdrop(window: WebviewWindow, backdrops: State<'_, Backdrops>) -> Option<BackdropImage> {
    backdrops.get(window.label())
}

/// How the user's regional format writes the time.
#[tauri::command]
pub fn clock_format() -> system::ClockFormat {
    system::clock_format()
}

/// Whether Windows settings allow glass. If they cannot be read, glass stays on.
#[tauri::command]
pub fn glass_allowed() -> bool {
    system::glass_allowed().unwrap_or_else(|error| {
        eprintln!("the glass settings could not be read: {error}");
        true
    })
}

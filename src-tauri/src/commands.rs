use tauri::{State, WebviewWindow};

use crate::desktop::Backdrops;
use crate::services::backdrop::BackdropImage;

/// The blurred wallpaper behind the calling window, once it has been painted.
#[tauri::command]
pub fn backdrop(window: WebviewWindow, backdrops: State<'_, Backdrops>) -> Option<BackdropImage> {
    backdrops.get(window.label())
}

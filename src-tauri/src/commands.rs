use tauri::{AppHandle, Manager, State, WebviewWindow};

use crate::desktop::{Backdrops, flyout};
use crate::services::backdrop::BackdropImage;
use crate::services::media::{MediaAction, MediaWatch, NowPlaying};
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

/// What is playing, if anything. `None` too if the media sessions cannot be followed.
#[tauri::command]
pub fn now_playing(app: AppHandle) -> Option<NowPlaying> {
    app.try_state::<MediaWatch>()?.current()
}

#[tauri::command]
pub fn media_action(app: AppHandle, action: MediaAction) {
    if let Some(media) = app.try_state::<MediaWatch>() {
        media.run(action);
    }
}

/// Opens the now playing flyout under the calling bar, centred on the widget at `left`..`right`
/// (CSS pixels), or closes it. Async because it may create the window, which deadlocks a command
/// that runs on the main thread.
#[tauri::command]
pub async fn toggle_flyout(
    app: AppHandle,
    window: WebviewWindow,
    left: f64,
    right: f64,
) -> Result<(), String> {
    flyout::toggle(&app, &window, left, right).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn close_flyout(app: AppHandle) {
    flyout::close(&app);
}

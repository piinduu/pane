use tauri::{AppHandle, Manager, State, WebviewWindow};

use crate::desktop::dock::ShownArea;
use crate::desktop::flyout::Panel;
use crate::desktop::previews::{self, PreviewPlace, WindowPreview};
use crate::desktop::{Backdrops, dock, flyout, hidden_icons};
use crate::services::appearance::{self, Appearance, AppearanceWatch};
use crate::services::apps::{AppsWatch, DockApp};
use crate::services::audio::{AudioWatch, Volume};
use crate::services::backdrop::BackdropImage;
use crate::services::battery::{Battery, BatteryWatch};
use crate::services::ink::BarInk;
use crate::services::media::{MediaAction, MediaWatch, NowPlaying};
use crate::services::network::{Network, NetworkWatch};
use crate::services::pages::SystemPage;
use crate::services::power::PowerAction;
use crate::services::radios::{RadioKind, Radios, RadiosWatch};
use crate::services::settings::{PageSettings, Settings, SettingsWatch};
use crate::services::system;

/// The blurred wallpaper behind the calling window, once it has been painted.
#[tauri::command]
pub fn backdrop(window: WebviewWindow, backdrops: State<'_, Backdrops>) -> Option<BackdropImage> {
    backdrops.glass(window.label())
}

/// The text colours of the calling menu bar, once the wallpaper behind it has been read.
#[tauri::command]
pub fn bar_ink(window: WebviewWindow, backdrops: State<'_, Backdrops>) -> Option<BarInk> {
    backdrops.ink(window.label())
}

/// The apps in the dock, or `None` until they have been read.
#[tauri::command]
pub fn dock_apps(app: AppHandle) -> Option<Vec<DockApp>> {
    match app.try_state::<AppsWatch>() {
        Some(apps) => apps.current(),
        // The settings cannot be followed, but the dock must still show up.
        None => Some(Vec::new()),
    }
}

/// Launches an app in the dock again, even if it is running.
#[tauri::command]
pub fn launch_app(app: AppHandle, id: String) -> Result<(), String> {
    with_dock_app(&app, &id, AppsWatch::launch)
}

/// Launches an app in the dock, brings it to the front, minimizes it or goes to its next window.
#[tauri::command]
pub fn activate_app(app: AppHandle, id: String) -> Result<(), String> {
    with_dock_app(&app, &id, AppsWatch::activate)
}

fn with_dock_app(
    app: &AppHandle,
    id: &str,
    act: fn(&AppsWatch, &str) -> bool,
) -> Result<(), String> {
    let done = app
        .try_state::<AppsWatch>()
        .is_some_and(|apps| act(&apps, id));
    if done {
        Ok(())
    } else {
        Err(format!("{id} is not in the dock"))
    }
}

/// The dock page shows what it has past the dock, such as the name of an app or the previews of
/// its windows, and the rest of its window is clipped away.
#[tauri::command]
pub fn set_dock_shown(
    app: AppHandle,
    window: WebviewWindow,
    areas: Vec<ShownArea>,
) -> Result<(), String> {
    only_dock(&window)?;
    dock::set_shown(&app, areas)
}

/// The dock page reports the size it laid the dock out at, in CSS pixels.
#[tauri::command]
pub fn set_dock_size(app: AppHandle, window: WebviewWindow, width: f64, height: f64) {
    if window.label() == dock::LABEL {
        dock::resize(&app, width, height);
    }
}

/// The dock page has laid the dock out on the monitor it moved to.
#[tauri::command]
pub fn dock_arrived(app: AppHandle, window: WebviewWindow, run: u32) {
    if window.label() == dock::LABEL {
        dock::arrive(&app, run);
    }
}

#[tauri::command]
pub async fn app_previews(
    app: AppHandle,
    window: WebviewWindow,
    id: String,
) -> Result<Vec<WindowPreview>, String> {
    only_dock(&window)?;
    let request = previews::next_request();
    tauri::async_runtime::spawn_blocking(move || previews::list(&app, &id, request))
        .await
        .map_err(|error| error.to_string())
}

/// The dock page has laid out the previews and the window shows them.
#[tauri::command]
pub fn show_previews(
    window: WebviewWindow,
    places: Vec<PreviewPlace>,
    fade: bool,
) -> Result<(), String> {
    only_dock(&window)?;
    previews::show(&window, &places, fade).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn hide_previews(app: AppHandle, window: WebviewWindow, fade: bool) -> Result<(), String> {
    only_dock(&window)?;
    if fade {
        previews::fade_out(&app);
    } else {
        previews::hide();
    }
    Ok(())
}

#[tauri::command]
pub fn focus_preview(window: WebviewWindow, handle: isize) -> Result<(), String> {
    only_dock(&window)?;
    previews::focus(handle);
    Ok(())
}

#[tauri::command]
pub fn close_preview(window: WebviewWindow, handle: isize) -> Result<(), String> {
    only_dock(&window)?;
    previews::close(handle);
    Ok(())
}

fn only_dock(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == dock::LABEL {
        Ok(())
    } else {
        Err("only the dock has window previews".into())
    }
}

/// How big the dock is drawn on its monitor, as a share of its full size.
#[tauri::command]
pub fn dock_scale(app: AppHandle) -> f64 {
    dock::size(&app)
}

/// How the user's regional format writes the time.
#[tauri::command]
pub fn clock_format() -> system::ClockFormat {
    system::clock_format()
}

/// What the user chose in `config.toml` that the pages draw. The defaults if it cannot be read.
#[tauri::command]
pub fn settings(app: AppHandle) -> PageSettings {
    match app.try_state::<SettingsWatch>() {
        Some(watch) => watch.current().page(),
        None => Settings::default().page(),
    }
}

/// Whether Windows settings allow glass. If they cannot be read, glass stays on.
#[tauri::command]
pub fn glass_allowed() -> bool {
    system::glass_allowed().unwrap_or_else(|error| {
        log_error!("the glass settings could not be read: {error}");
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

/// Opens `panel` in the flyout under the calling bar, centred on the widget at `left`..`right`
/// (CSS pixels), or closes it. Async because it may create the window, which deadlocks a command
/// that runs on the main thread.
#[tauri::command]
pub async fn toggle_flyout(
    app: AppHandle,
    window: WebviewWindow,
    panel: Panel,
    left: f64,
    right: f64,
) -> Result<(), String> {
    flyout::toggle(&app, &window, panel, left, right).map_err(|error| error.to_string())
}

/// Grows the open `panel` by `by` logical pixels, for a list it unfolds.
#[tauri::command]
pub async fn grow_flyout(app: AppHandle, panel: Panel, by: f64) -> Result<(), String> {
    flyout::grow(&app, panel, by).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn close_flyout(app: AppHandle) {
    flyout::close(&app);
}

/// Closes the flyout and the taskbar's hidden icons, on any press on the menu bar or the dock.
#[tauri::command]
pub fn close_flyout_and_hidden_icons(app: AppHandle) {
    hidden_icons::close_with_flyout(&app);
}

#[tauri::command]
pub fn flyout_panel() -> Panel {
    flyout::panel()
}

/// Opens the taskbar's hidden icons under the calling bar, centred on the button at `left`..`right`
/// (CSS pixels), or closes them. Async because it waits for the taskbar, which the main thread
/// must never do.
#[tauri::command]
pub async fn toggle_hidden_icons(
    app: AppHandle,
    window: WebviewWindow,
    left: f64,
    right: f64,
) -> Result<(), String> {
    hidden_icons::toggle(&app, &window, left, right)
}

/// Opens a Windows page for what Pane does not do itself.
#[tauri::command]
pub fn open_system_page(page: SystemPage) {
    page.open();
}

/// Locks, sleeps, restarts, shuts down or signs out, from the Pane menu. Async because sleeping
/// does not return until the computer wakes up, and the main thread must not wait for that.
#[tauri::command]
pub async fn power_action(
    app: AppHandle,
    window: WebviewWindow,
    action: PowerAction,
) -> Result<(), String> {
    require_pane_menu(&window)?;
    flyout::close(&app);
    action.run()
}

#[tauri::command]
pub fn quit_pane(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    require_pane_menu(&window)?;
    flyout::close(&app);
    app.exit(0);
    Ok(())
}

fn require_pane_menu(window: &WebviewWindow) -> Result<(), String> {
    let visible = window.is_visible().unwrap_or(false);
    if is_pane_menu(window.label(), flyout::panel(), visible) {
        Ok(())
    } else {
        Err("only the Pane menu can do this".into())
    }
}

/// Ending the session is for the flyout while it is open on the menu, not for any page of Pane.
/// Once it has closed, a second call of the same click finds it hidden.
fn is_pane_menu(label: &str, shown: Panel, visible: bool) -> bool {
    label == flyout::LABEL && shown == Panel::Pane && visible
}

/// The connection the menu bar shows. `None` if nothing is connected, or if it cannot be
/// followed.
#[tauri::command]
pub fn network(app: AppHandle) -> Option<Network> {
    app.try_state::<NetworkWatch>()?.current()
}

/// The volume of the default output device. `None` if there is none, or if it cannot be followed.
#[tauri::command]
pub fn volume(app: AppHandle) -> Option<Volume> {
    app.try_state::<AudioWatch>()?.current()
}

/// Sets the volume of the default output device, in percent.
#[tauri::command]
pub fn set_volume(app: AppHandle, level: u8) {
    if let Some(audio) = app.try_state::<AudioWatch>() {
        audio.set_level(level);
    }
}

#[tauri::command]
pub fn set_muted(app: AppHandle, muted: bool) {
    if let Some(audio) = app.try_state::<AudioWatch>() {
        audio.set_muted(muted);
    }
}

#[tauri::command]
pub fn set_audio_output(app: AppHandle, id: String) {
    if let Some(audio) = app.try_state::<AudioWatch>() {
        audio.set_output(id);
    }
}

/// The battery the menu bar shows. `None` if there is none, or if it cannot be followed.
#[tauri::command]
pub fn battery(app: AppHandle) -> Option<Battery> {
    app.try_state::<BatteryWatch>()?.current()
}

/// The Wi-Fi and Bluetooth radios, none if they cannot be followed.
#[tauri::command]
pub fn radios(app: AppHandle) -> Radios {
    app.try_state::<RadiosWatch>()
        .map(|radios| radios.current())
        .unwrap_or_default()
}

#[tauri::command]
pub fn set_radio(app: AppHandle, kind: RadioKind, on: bool) {
    if let Some(radios) = app.try_state::<RadiosWatch>() {
        radios.switch(kind, on);
    }
}

/// Dark or light mode and the accent colour. `None` until read, or if it cannot be followed.
#[tauri::command]
pub fn appearance(app: AppHandle) -> Option<Appearance> {
    app.try_state::<AppearanceWatch>()?.current()
}

#[tauri::command]
pub fn set_dark_mode(dark: bool) {
    appearance::set_dark(dark);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_flyout_showing_the_pane_menu_may_end_the_session() {
        assert!(is_pane_menu(flyout::LABEL, Panel::Pane, true));
        assert!(!is_pane_menu(flyout::LABEL, Panel::Volume, true));
        assert!(!is_pane_menu("dock", Panel::Pane, true));
        assert!(!is_pane_menu("menubar-DISPLAY1", Panel::Pane, true));
    }

    #[test]
    fn a_flyout_that_has_closed_may_not_end_the_session() {
        assert!(!is_pane_menu(flyout::LABEL, Panel::Pane, false));
    }
}

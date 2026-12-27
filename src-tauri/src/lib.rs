// First, for its `log_error!` to reach the modules after it.
#[macro_use]
mod services;

mod commands;
mod desktop;

use std::path::PathBuf;

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use desktop::dock;
use desktop::flyout::{self, Panel};
use services::appearance::AppearanceWatch;
use services::apps::AppsWatch;
use services::audio::AudioWatch;
use services::autostart;
use services::battery::BatteryWatch;
use services::config;
use services::media::MediaWatch;
use services::network::NetworkWatch;
use services::radios::RadiosWatch;
use services::settings::SettingsWatch;
use services::system::GlassWatch;

const APPEARANCE_EVENT: &str = "appearance-changed";
const BATTERY_EVENT: &str = "battery-changed";
const DOCK_APPS_EVENT: &str = "dock-apps-changed";
const DOCK_WINDOWS_EVENT: &str = "dock-windows-changed";
const GLASS_EVENT: &str = "glass-changed";
const MEDIA_EVENT: &str = "media-changed";
const NETWORK_EVENT: &str = "network-changed";
const RADIOS_EVENT: &str = "radios-changed";
const SETTINGS_EVENT: &str = "settings-changed";
const VOLUME_EVENT: &str = "volume-changed";

pub fn run() {
    let mut context = tauri::generate_context!();
    // The dock comes from tauri.conf.json; the menu bars get the same arguments in their builder.
    for window in &mut context.config_mut().app.windows {
        window.additional_browser_args = Some(desktop::BROWSER_ARGS.into());
    }

    tauri::Builder::default()
        // Must be registered first so a second launch exits before creating any window.
        .plugin(tauri_plugin_single_instance::init(|_app, _args, _cwd| {}))
        .plugin(desktop::start_plugin())
        .manage(desktop::Backdrops::default())
        .invoke_handler(tauri::generate_handler![
            commands::activate_app,
            commands::app_previews,
            commands::appearance,
            commands::backdrop,
            commands::bar_ink,
            commands::battery,
            commands::clock_format,
            commands::close_flyout,
            commands::close_flyout_and_hidden_icons,
            commands::close_preview,
            commands::dock_apps,
            commands::dock_arrived,
            commands::dock_scale,
            commands::flyout_panel,
            commands::focus_preview,
            commands::grow_flyout,
            commands::glass_allowed,
            commands::settings,
            commands::hide_previews,
            commands::launch_app,
            commands::media_action,
            commands::network,
            commands::now_playing,
            commands::open_system_page,
            commands::power_action,
            commands::quit_pane,
            commands::radios,
            commands::set_audio_output,
            commands::set_dark_mode,
            commands::set_dock_shown,
            commands::set_dock_size,
            commands::set_muted,
            commands::set_radio,
            commands::set_volume,
            commands::show_previews,
            commands::toggle_flyout,
            commands::toggle_hidden_icons,
            commands::volume
        ])
        .on_window_event(|window, event| match event {
            // The flyout takes focus, so Alt+F4 reaches it, and that only means closing it. Hidden,
            // it gets no keys: a close request then comes from outside (taskkill picks one of
            // Pane's windows), and quits the whole app as for the other windows.
            WindowEvent::CloseRequested { api, .. } if window.label() == flyout::LABEL => {
                api.prevent_close();
                if window.is_visible().unwrap_or(false) {
                    flyout::close(window.app_handle());
                } else {
                    window.app_handle().exit(0);
                }
            }
            // Pane's other windows are never closed one by one: a close request on any of them
            // (taskkill, WM_CLOSE) quits the whole app so it goes through RunEvent::Exit and its
            // cleanup.
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                window.app_handle().exit(0);
            }
            // Like the flyouts of Windows, it closes when the user clicks anywhere else.
            WindowEvent::Focused(false) if window.label() == flyout::LABEL => {
                flyout::lost_focus(window.app_handle());
            }
            _ => {}
        })
        .setup(|app| {
            // Before the windows: reading the icons takes longer than making them.
            watch_apps(app.handle());
            desktop::setup(app.handle());
            // After the windows exist: starting it before them made WebView2 run one more
            // renderer process (~30 MB, measured in release).
            watch_glass(app.handle());
            watch_media(app.handle());
            watch_audio(app.handle());
            watch_network(app.handle());
            watch_battery(app.handle());
            watch_radios(app.handle());
            watch_appearance(app.handle());
            watch_settings(app.handle());
            Ok(())
        })
        .build(context)
        .expect("failed to build Pane")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                desktop::teardown(app);
            }
        });
}

fn watch_glass(app: &AppHandle) {
    let emitter = app.clone();
    match GlassWatch::start(move |allowed| {
        if let Err(error) = emitter.emit(GLASS_EVENT, allowed) {
            log_error!("the glass change could not be sent: {error}");
        }
    }) {
        // Kept in the app state so the watch lives as long as Pane.
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("the glass settings cannot be watched: {error}"),
    }
}

fn watch_media(app: &AppHandle) {
    let emitter = app.clone();
    match MediaWatch::start(move |now_playing| {
        if now_playing.is_none() {
            flyout::close_if_showing(&emitter, Panel::Media);
        }
        if let Err(error) = emitter.emit(MEDIA_EVENT, now_playing) {
            log_error!("the media change could not be sent: {error}");
        }
    }) {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("media sessions cannot be followed: {error}"),
    }
}

fn watch_audio(app: &AppHandle) {
    let emitter = app.clone();
    match AudioWatch::start(move |volume| {
        if volume.is_none() {
            flyout::close_if_showing(&emitter, Panel::Volume);
        }
        if let Err(error) = emitter.emit(VOLUME_EVENT, volume) {
            log_error!("the volume could not be sent: {error}");
        }
    }) {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("the volume cannot be followed: {error}"),
    }
}

fn watch_network(app: &AppHandle) {
    let emitter = app.clone();
    match NetworkWatch::start(move |network| {
        if let Err(error) = emitter.emit(NETWORK_EVENT, network) {
            log_error!("the network could not be sent: {error}");
        }
    }) {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("the network cannot be followed: {error}"),
    }
}

fn watch_battery(app: &AppHandle) {
    let emitter = app.clone();
    match BatteryWatch::start(move |battery| {
        if let Err(error) = emitter.emit(BATTERY_EVENT, battery) {
            log_error!("the battery could not be sent: {error}");
        }
    }) {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("the battery cannot be followed: {error}"),
    }
}

fn watch_radios(app: &AppHandle) {
    let emitter = app.clone();
    match RadiosWatch::start(move |radios| {
        if let Err(error) = emitter.emit(RADIOS_EVENT, radios) {
            log_error!("the radios could not be sent: {error}");
        }
    }) {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("the radios cannot be followed: {error}"),
    }
}

fn watch_appearance(app: &AppHandle) {
    let emitter = app.clone();
    match AppearanceWatch::start(move |appearance| {
        if let Err(error) = emitter.emit(APPEARANCE_EVENT, appearance) {
            log_error!("the appearance could not be sent: {error}");
        }
    }) {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("the appearance cannot be followed: {error}"),
    }
}

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    match app.path().app_config_dir() {
        Ok(dir) => Some(dir.join(config::FILE_NAME)),
        Err(error) => {
            log_error!("the settings folder is unknown: {error}");
            None
        }
    }
}

fn watch_settings(app: &AppHandle) {
    let Some(path) = config_path(app) else {
        return;
    };
    let handle = app.clone();
    let started = SettingsWatch::start(path, move |settings| {
        if let Err(error) = handle.emit(SETTINGS_EVENT, settings.page()) {
            log_error!("the settings could not be sent: {error}");
        }
        autostart::apply(settings.autostart);
        desktop::apply_settings(&handle, settings);
    });
    match started {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("the settings cannot be read: {error}"),
    }
}

fn watch_apps(app: &AppHandle) {
    let Some(path) = config_path(app) else {
        return;
    };
    let emitter = app.clone();
    let windows_emitter = app.clone();
    let started = AppsWatch::start(
        path,
        dock::icon_size(app),
        move |apps| {
            if let Err(error) = emitter.emit(DOCK_APPS_EVENT, apps) {
                log_error!("the dock apps could not be sent: {error}");
            }
        },
        move || {
            if let Err(error) = windows_emitter.emit(DOCK_WINDOWS_EVENT, ()) {
                log_error!("the change of app windows could not be sent: {error}");
            }
        },
    );
    match started {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => log_error!("the pinned apps cannot be read: {error}"),
    }
}

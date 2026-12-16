mod commands;
mod desktop;
mod services;

use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};

use services::media::MediaWatch;
use services::system::GlassWatch;

const GLASS_EVENT: &str = "glass-changed";
const MEDIA_EVENT: &str = "media-changed";

pub fn run() {
    let mut context = tauri::generate_context!();
    // The dock comes from tauri.conf.json; the menu bars get the same arguments in their builder.
    for window in &mut context.config_mut().app.windows {
        window.additional_browser_args = Some(desktop::BROWSER_ARGS.into());
    }

    tauri::Builder::default()
        // Must be registered first so a second launch exits before creating any window.
        .plugin(tauri_plugin_single_instance::init(|_app, _args, _cwd| {}))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .manage(desktop::Backdrops::default())
        .invoke_handler(tauri::generate_handler![
            commands::backdrop,
            commands::clock_format,
            commands::glass_allowed,
            commands::media_action,
            commands::now_playing
        ])
        // Pane's windows are never closed one by one: a close request on any of them (taskkill,
        // WM_CLOSE) quits the whole app so it goes through RunEvent::Exit and its cleanup.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                window.app_handle().exit(0);
            }
        })
        .setup(|app| {
            desktop::setup(app.handle());
            // After the windows exist: starting it before them made WebView2 run one more
            // renderer process (~30 MB, measured in release).
            watch_glass(app.handle());
            watch_media(app.handle());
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
            eprintln!("the glass change could not be sent: {error}");
        }
    }) {
        // Kept in the app state so the watch lives as long as Pane.
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => eprintln!("the glass settings cannot be watched: {error}"),
    }
}

fn watch_media(app: &AppHandle) {
    let emitter = app.clone();
    match MediaWatch::start(move |now_playing| {
        if let Err(error) = emitter.emit(MEDIA_EVENT, now_playing) {
            eprintln!("the media change could not be sent: {error}");
        }
    }) {
        Ok(watch) => {
            app.manage(watch);
        }
        Err(error) => eprintln!("media sessions cannot be followed: {error}"),
    }
}

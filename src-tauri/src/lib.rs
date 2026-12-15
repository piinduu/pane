mod commands;
mod desktop;
mod services;

use tauri::{Manager, RunEvent, WindowEvent};

pub fn run() {
    tauri::Builder::default()
        // Must be registered first so a second launch exits before creating any window.
        .plugin(tauri_plugin_single_instance::init(|_app, _args, _cwd| {}))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .invoke_handler(tauri::generate_handler![])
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
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build Pane")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                desktop::teardown(app);
            }
        });
}

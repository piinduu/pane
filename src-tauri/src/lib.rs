mod commands;
mod desktop;
mod services;

use tauri::RunEvent;

pub fn run() {
    tauri::Builder::default()
        // Must be registered first so a second launch exits before creating any window.
        .plugin(tauri_plugin_single_instance::init(|_app, _args, _cwd| {}))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .invoke_handler(tauri::generate_handler![])
        .setup(|app| {
            desktop::setup(app.handle())?;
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

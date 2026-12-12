mod appbar;
mod menubar;

use tauri::AppHandle;

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    menubar::create_all(app)
}

pub fn teardown(app: &AppHandle) {
    menubar::destroy_all(app);
}

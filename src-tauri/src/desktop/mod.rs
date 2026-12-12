mod appbar;
mod fullscreen;
mod menubar;
mod monitor;

use std::cell::RefCell;
use std::collections::HashSet;
use std::sync::OnceLock;

use tauri::{AppHandle, Manager};

static APP: OnceLock<AppHandle> = OnceLock::new();

thread_local! {
    static HIDDEN: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    APP.get_or_init(|| app.clone());
    menubar::create_all(app)?;
    fullscreen::watch(on_fullscreen_changed);
    on_fullscreen_changed();
    Ok(())
}

pub fn teardown(app: &AppHandle) {
    fullscreen::unwatch();
    menubar::destroy_all(app);
}

fn on_fullscreen_changed() {
    let Some(app) = APP.get() else {
        return;
    };
    let covered = fullscreen::refresh();

    for (label, window) in app.webview_windows() {
        let Ok(hwnd) = window.hwnd() else {
            continue;
        };
        let cover = covered.contains(&monitor::of(hwnd));
        let hidden_by_us = HIDDEN.with_borrow(|hidden| hidden.contains(&label));

        let result = if cover && !hidden_by_us && window.is_visible().unwrap_or(false) {
            HIDDEN.with_borrow_mut(|hidden| hidden.insert(label.clone()));
            window.hide()
        } else if !cover && hidden_by_us {
            HIDDEN.with_borrow_mut(|hidden| hidden.remove(&label));
            window.show()
        } else {
            Ok(())
        };
        if let Err(error) = result {
            eprintln!("{label} could not change visibility: {error}");
        }
    }
}

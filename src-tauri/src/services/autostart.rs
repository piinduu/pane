//! Starting Pane when the user signs in. A build that is not for development turns it on the
//! first time it runs; after that the choice is the user's, in the Startup apps of Windows
//! Settings, and Pane does not turn it back on.

use std::fmt::Display;
use std::fs;
use std::path::Path;

use tauri::{AppHandle, Manager};
use tauri_plugin_autostart::ManagerExt;

const OFFERED_FILE_NAME: &str = "autostart-offered";

pub fn enable_on_first_run(app: &AppHandle) {
    // A development build would register the debug executable.
    if cfg!(debug_assertions) {
        return;
    }
    match app.path().app_local_data_dir() {
        Ok(dir) => enable_once(&dir, || app.autolaunch().enable()),
        Err(error) => {
            eprintln!("autostart cannot be offered, the app data folder is unknown: {error}")
        }
    }
}

// The marker is written only after enabling worked, so a failure is tried again on the next run.
fn enable_once<E: Display>(dir: &Path, enable: impl FnOnce() -> Result<(), E>) {
    let marker = dir.join(OFFERED_FILE_NAME);
    if marker.exists() {
        return;
    }
    if let Err(error) = enable() {
        eprintln!("autostart could not be turned on: {error}");
        return;
    }
    if let Err(error) = fs::create_dir_all(dir).and_then(|()| fs::write(&marker, [])) {
        eprintln!("autostart was turned on but not recorded: {error}");
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("pane-autostart-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_first_run_turns_it_on_and_records_it() {
        let dir = scratch("first");
        let calls = Cell::new(0);

        enable_once(&dir, || {
            calls.set(calls.get() + 1);
            Ok::<(), String>(())
        });

        assert_eq!(calls.get(), 1);
        assert!(dir.join(OFFERED_FILE_NAME).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_later_run_leaves_the_users_choice_alone() {
        let dir = scratch("later");
        enable_once(&dir, || Ok::<(), String>(()));
        let calls = Cell::new(0);

        enable_once(&dir, || {
            calls.set(calls.get() + 1);
            Ok::<(), String>(())
        });

        assert_eq!(calls.get(), 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_failure_is_tried_again_on_the_next_run() {
        let dir = scratch("failed");

        enable_once(&dir, || Err("denied"));

        assert!(!dir.join(OFFERED_FILE_NAME).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

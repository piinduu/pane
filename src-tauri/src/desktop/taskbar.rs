//! Windows' own taskbar, set to hide itself while Pane runs so that the dock takes its place.
//! The user's setting is saved to a file before it changes, and put back when Pane exits and
//! again when it starts, in case the last run did not get to exit cleanly.

use std::fs;
use std::io;
use std::path::Path;

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, HWND, LPARAM};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_BINARY, RRF_RT_REG_BINARY, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{
    ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::{PCWSTR, w};

const FILE_NAME: &str = "taskbar-state";

// Where Explorer keeps the taskbar's settings between runs. Not documented, but stable since
// Windows 8: byte 8 of `Settings` holds the auto-hide flag in its lowest bit.
const SETTINGS_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3");
const SETTINGS_VALUE: PCWSTR = w!("Settings");
const AUTO_HIDE_BYTE: usize = 8;
const AUTO_HIDE_BIT: u8 = 0x01;

/// Sets the taskbar to hide itself, after saving the user's setting in `dir`.
pub fn hide(dir: &Path) {
    restore(dir);
    rehide(dir);
}

/// Hides the taskbar again, for when Explorer creates it anew. Explorer stores the setting only
/// shortly after it starts, not when it changes, so after a crash or a forced restart the taskbar
/// comes back shown. Explorer may also not have been running when Pane started, and then nothing
/// was hidden yet.
pub fn rehide(dir: &Path) {
    // Without the taskbar its state reads as 0, the same as "always shown", and saving that could
    // later undo a user's own auto-hide. It is missing while Explorer starts or restarts.
    let Some(taskbar) = taskbar() else {
        eprintln!("the taskbar is not there yet, so it stays as it is");
        return;
    };
    let current = state(taskbar);
    // Already hidden: by the user, or by Pane before a broadcast that was not a restart.
    if current & ABS_AUTOHIDE != 0 {
        return;
    }
    let path = dir.join(FILE_NAME);
    // A saved setting is the user's from before Pane changed it; the current one is Explorer's
    // after a restart.
    if saved(&path).is_none()
        && let Err(error) = save(&path, current)
    {
        // Changing it without a copy could leave it changed for good after a crash.
        eprintln!("the taskbar setting could not be saved, so it stays as it is: {error}");
        return;
    }
    set(taskbar, current | ABS_AUTOHIDE);
}

/// Puts back the setting saved in `dir`, if there is one.
pub fn restore(dir: &Path) {
    let path = dir.join(FILE_NAME);
    let Some(original) = saved(&path) else {
        return;
    };
    // Explorer stores the setting only shortly after it starts, and if Pane hid the taskbar by
    // then, the stored one is Pane's. Putting back only the running taskbar would leave it hidden
    // from the next sign-in on.
    let stored = store_auto_hide(original & ABS_AUTOHIDE != 0)
        .inspect_err(|error| eprintln!("the stored taskbar setting could not be put back: {error}"))
        .is_ok();
    // In both cases the file stays for the next try: it is the only copy of the user's setting.
    let Some(taskbar) = taskbar() else {
        eprintln!("the taskbar is not there, so its setting is put back later");
        return;
    };
    if state(taskbar) != original {
        set(taskbar, original);
    }
    if !stored {
        return;
    }
    if let Err(error) = fs::remove_file(&path) {
        eprintln!("the saved taskbar setting could not be removed: {error}");
    }
}

fn taskbar() -> Option<HWND> {
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.ok()
}

fn state(taskbar: HWND) -> u32 {
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data(taskbar)) as u32 }
}

fn set(taskbar: HWND, state: u32) {
    let mut abd = APPBARDATA {
        lParam: LPARAM(state as isize),
        ..data(taskbar)
    };
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut abd) };
}

fn store_auto_hide(on: bool) -> windows::core::Result<()> {
    // The value is 48 bytes; a much larger one fails with ERROR_MORE_DATA and is left alone.
    let mut settings = [0u8; 256];
    let mut size = settings.len() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            SETTINGS_KEY,
            SETTINGS_VALUE,
            RRF_RT_REG_BINARY,
            None,
            Some(settings.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    // A profile where Explorer has stored nothing yet has nothing of Pane's to undo.
    if read == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    read.ok()?;
    let settings = &mut settings[..size as usize];
    if !patch_auto_hide(settings, on) {
        return Ok(());
    }
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            SETTINGS_KEY,
            SETTINGS_VALUE,
            REG_BINARY.0,
            Some(settings.as_ptr().cast()),
            size,
        )
    }
    .ok()
}

/// Sets the auto-hide flag in Explorer's stored settings, and tells whether that changed them.
fn patch_auto_hide(settings: &mut [u8], on: bool) -> bool {
    let Some(byte) = settings.get_mut(AUTO_HIDE_BYTE) else {
        return false;
    };
    let before = *byte;
    if on {
        *byte |= AUTO_HIDE_BIT;
    } else {
        *byte &= !AUTO_HIDE_BIT;
    }
    *byte != before
}

fn data(taskbar: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: taskbar,
        ..Default::default()
    }
}

fn saved(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

// Written aside and renamed into place: a half-written file would read as no setting at all, and
// the next start would save the hidden taskbar as the user's choice.
fn save(path: &Path, state: u32) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let partial = path.with_extension("partial");
    fs::write(&partial, state.to_string())?;
    fs::rename(&partial, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_setting_reads_back() {
        let dir = std::env::temp_dir().join(format!("pane-taskbar-test-{}", std::process::id()));
        let path = dir.join(FILE_NAME);

        save(&path, 3).unwrap();

        assert_eq!(saved(&path), Some(3));
        assert!(!path.with_extension("partial").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_setting_replaces_the_saved_one() {
        let dir = std::env::temp_dir().join(format!("pane-taskbar-again-{}", std::process::id()));
        let path = dir.join(FILE_NAME);

        save(&path, 3).unwrap();
        save(&path, 0).unwrap();

        assert_eq!(saved(&path), Some(0));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn auto_hide_changes_only_its_bit() {
        let mut settings = [0xAA; 48];
        settings[AUTO_HIDE_BYTE] = 0x02;

        assert!(patch_auto_hide(&mut settings, true));
        assert_eq!(settings[AUTO_HIDE_BYTE], 0x03);
        assert!(patch_auto_hide(&mut settings, false));
        assert_eq!(settings[AUTO_HIDE_BYTE], 0x02);
        assert!(
            settings
                .iter()
                .enumerate()
                .all(|(i, &b)| i == AUTO_HIDE_BYTE || b == 0xAA)
        );
    }

    #[test]
    fn auto_hide_already_as_wanted_is_no_change() {
        let mut settings = [0u8; 48];
        settings[AUTO_HIDE_BYTE] = 0x03;

        assert!(!patch_auto_hide(&mut settings, true));
        assert_eq!(settings[AUTO_HIDE_BYTE], 0x03);
    }

    #[test]
    fn settings_too_short_are_left_alone() {
        let mut settings = [0u8; AUTO_HIDE_BYTE];

        assert!(!patch_auto_hide(&mut settings, true));
        assert_eq!(settings, [0u8; AUTO_HIDE_BYTE]);
    }

    #[test]
    fn a_missing_or_broken_file_has_no_setting() {
        let dir = std::env::temp_dir().join(format!("pane-taskbar-bad-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        assert_eq!(saved(&path), None);

        save(&path, 0).unwrap();
        fs::write(&path, "hidden").unwrap();

        assert_eq!(saved(&path), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}

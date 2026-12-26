//! Windows' own taskbars, hidden while Pane runs so that the dock takes their place. They are set
//! to hide themselves, which frees their strip of the screen, and their windows are hidden too, so
//! they do not slide up at the screen edge. Explorer shows them again whenever it lays the screen
//! out, so they are made transparent as well. The user's setting is saved to a file before it
//! changes, and put back when Pane exits and again when it starts, in case the last run did not
//! get to exit cleanly.

use std::cell::Cell;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::{COLORREF, ERROR_FILE_NOT_FOUND, HWND, LPARAM};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_BINARY, RRF_RT_REG_BINARY, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::{
    ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, FindWindowExW, FindWindowW,
    GWL_EXSTYLE, GetWindowLongPtrW, IsWindowVisible, LWA_ALPHA, OBJID_WINDOW, SW_HIDE, SW_SHOWNA,
    SetLayeredWindowAttributes, SetWindowLongPtrW, ShowWindowAsync, WINEVENT_OUTOFCONTEXT,
    WS_EX_LAYERED,
};
use windows::core::{PCWSTR, w};

use crate::services::window::{class_name, process_of};
use crate::services::{app_windows, hidden_icons};

const SETTING_FILE_NAME: &str = "taskbar-state";
const HIDDEN_MARKER_FILE_NAME: &str = "taskbar-hidden";

const MAIN_CLASS: PCWSTR = w!("Shell_TrayWnd");
const SECONDARY_CLASS: PCWSTR = w!("Shell_SecondaryTrayWnd");

// Where Explorer keeps the taskbar's settings between runs. Not documented, but stable since
// Windows 8: byte 8 of `Settings` holds the auto-hide flag in its lowest bit.
const SETTINGS_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3");
const SETTINGS_VALUE: PCWSTR = w!("Settings");
const AUTO_HIDE_BYTE: usize = 8;
const AUTO_HIDE_BIT: u8 = 0x01;

/// Set when Pane gives the taskbar back or quits, so that a hide still under way does not undo it.
static CANCELLED: AtomicBool = AtomicBool::new(false);

const EVENTS: [u32; 2] = [EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND];

thread_local! {
    static HOOKS: Cell<[Option<HWINEVENTHOOK>; EVENTS.len()]> =
        const { Cell::new([None; EVENTS.len()]) };
}

pub fn hide(dir: &Path) {
    restore(dir);
    rehide(dir);
}

/// Hides the taskbars again, for when Explorer creates them anew. Explorer stores the auto-hide
/// setting only shortly after it starts, not when it changes, so after a crash or a forced restart
/// the taskbar comes back shown. Explorer may also not have been running when Pane started, and
/// then nothing was hidden yet.
pub fn rehide(dir: &Path) {
    CANCELLED.store(false, Ordering::SeqCst);
    if let Some(pending) = begin(dir)
        && pending.apply()
    {
        finish(dir, &pending);
    }
}

/// A taskbar that is to be hidden. Turning on its auto-hide makes Explorer lay everything out again
/// and takes about 400 ms, so `apply` can run on another thread.
pub struct Pending {
    /// An `HWND`, as a number so that it can cross threads: it is only a handle to Explorer's window.
    taskbar: isize,
    process: u32,
    state: u32,
    /// The taskbars on screen when it began. Once auto-hide is on, Explorer takes them off the
    /// screen by itself, and they still have to be hidden for good.
    shown: Vec<isize>,
}

pub fn begin(dir: &Path) -> Option<Pending> {
    // Without the taskbar its state reads as 0, the same as "always shown", and saving that could
    // later undo a user's own auto-hide. It is missing while Explorer starts or restarts.
    let Some(taskbar) = taskbar() else {
        log_error!("the taskbar is not there yet, so it stays as it is");
        return None;
    };
    let state = state(taskbar);
    // A saved setting is the user's from before Pane changed it; the current one is Explorer's
    // after a restart.
    if state & ABS_AUTOHIDE == 0
        && saved(&dir.join(SETTING_FILE_NAME)).is_none()
        && let Err(error) = save(&dir.join(SETTING_FILE_NAME), state)
    {
        // Changing it without a copy could leave it changed for good after a crash.
        log_error!("the taskbar setting could not be saved, so it stays as it is: {error}");
        return None;
    }
    Some(Pending {
        taskbar: taskbar.0 as isize,
        process: process_of(taskbar),
        state,
        shown: taskbars()
            .into_iter()
            .filter(|&taskbar| is_shown(taskbar))
            .map(|taskbar| taskbar.0 as isize)
            .collect(),
    })
}

impl Pending {
    /// Turns auto-hide on, and tells whether the taskbar now hides itself. Hidden without auto-hide,
    /// the taskbar would still keep its strip of the screen empty. Safe to call from any thread.
    pub fn apply(&self) -> bool {
        if CANCELLED.load(Ordering::SeqCst) {
            return false;
        }
        let taskbar = HWND(self.taskbar as *mut _);
        // Already set: by the user, or by Pane before a broadcast that was not a restart.
        if self.state & ABS_AUTOHIDE != 0 {
            return true;
        }
        set(taskbar, self.state | ABS_AUTOHIDE);
        state(taskbar) & ABS_AUTOHIDE != 0
    }
}

/// Hides the taskbar windows once `Pending::apply` has turned auto-hide on. Must run on the thread
/// that handles messages, since it watches Explorer with a hook.
pub fn finish(dir: &Path, pending: &Pending) {
    // Explorer restarted while auto-hide was being turned on: this is a taskbar that is gone.
    if taskbar().map(|taskbar| taskbar.0 as isize) != Some(pending.taskbar) {
        rehide(dir);
        return;
    }
    hide_taskbars(dir, pending.process, &pending.shown);
}

/// Stops a hide that has not turned auto-hide on yet. Called before `restore`.
pub fn cancel() {
    CANCELLED.store(true, Ordering::SeqCst);
}

pub fn restore(dir: &Path) {
    show_taskbars(dir);
    restore_auto_hide(dir);
}

fn restore_auto_hide(dir: &Path) {
    let path = dir.join(SETTING_FILE_NAME);
    let Some(original) = saved(&path) else {
        return;
    };
    // Explorer stores the setting only shortly after it starts, and if Pane hid the taskbar by
    // then, the stored one is Pane's. Putting back only the running taskbar would leave it hidden
    // from the next sign-in on.
    let stored = store_auto_hide(original & ABS_AUTOHIDE != 0)
        .inspect_err(|error| {
            log_error!("the stored taskbar setting could not be put back: {error}")
        })
        .is_ok();
    // In both cases the file stays for the next try: it is the only copy of the user's setting.
    let Some(taskbar) = taskbar() else {
        log_error!("the taskbar is not there, so its setting is put back later");
        return;
    };
    if state(taskbar) != original {
        set(taskbar, original);
    }
    if !stored {
        return;
    }
    if let Err(error) = fs::remove_file(&path) {
        log_error!("the saved taskbar setting could not be removed: {error}");
    }
}

fn hide_taskbars(dir: &Path, explorer_process: u32, shown_before: &[isize]) {
    // Process 0 means the taskbar is already gone, and a hook on it would watch every process.
    if explorer_process == 0 {
        return;
    }
    let marker = dir.join(HIDDEN_MARKER_FILE_NAME);
    // Watched first: a taskbar Explorer creates while they are listed is then hidden as it shows.
    watch(explorer_process);
    let shown: Vec<HWND> = taskbars()
        .into_iter()
        .filter(|&t| is_shown(t) || shown_before.contains(&(t.0 as isize)))
        .collect();
    if !should_hide(!shown.is_empty(), marker.exists()) {
        unwatch();
        return;
    }
    if let Err(error) = create_marker(&marker) {
        // Only the marker tells the next start to show them again after a crash.
        log_error!("the taskbars could not be marked as hidden, so they stay shown: {error}");
        unwatch();
        return;
    }
    taskbars().into_iter().for_each(make_transparent);
    for taskbar in shown {
        hide_async(taskbar);
    }
}

/// Taskbars already hidden when Pane started, and not by Pane, belong to whoever hid them.
fn should_hide(any_shown: bool, marked: bool) -> bool {
    any_shown || marked
}

fn show_taskbars(dir: &Path) {
    unwatch();
    let marker = dir.join(HIDDEN_MARKER_FILE_NAME);
    if !marker.exists() {
        return;
    }
    // A taskbar missing now is created shown by Explorer, so the marker has done its job.
    for taskbar in taskbars() {
        make_opaque(taskbar);
        // Even one that is shown: a hide may still be on its way to Explorer, and this comes after it.
        unsafe {
            let _ = ShowWindowAsync(taskbar, SW_SHOWNA);
        }
    }
    if let Err(error) = fs::remove_file(&marker) {
        log_error!("the hidden taskbars marker could not be removed: {error}");
    }
}

// Explorer shows a taskbar again on its own, for example the one of a monitor just plugged in.
// It also focuses a hidden one, on Win+T, Win+B or when the last window in front closes.
fn watch(explorer_process: u32) {
    unwatch();
    HOOKS.set(EVENTS.map(|event| {
        let hook = unsafe {
            SetWinEventHook(
                event,
                event,
                None,
                Some(on_event),
                explorer_process,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_invalid() {
            log_error!("event {event:#x} of the hidden taskbars cannot be watched");
            return None;
        }
        Some(hook)
    }));
}

fn unwatch() {
    // Reached from the panic hook too, possibly while the thread is ending.
    let hooks = HOOKS.try_with(Cell::take).unwrap_or_default();
    for hook in hooks.into_iter().flatten() {
        let _ = unsafe { UnhookWinEvent(hook) };
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJID_WINDOW.0 || child != CHILDID_SELF as i32 || !is_taskbar(window) {
        return;
    }
    if event == EVENT_OBJECT_SHOW {
        make_transparent(window);
        hide_async(window);
    } else if !hidden_icons::in_use() {
        app_windows::take_focus_from(window);
    }
}

// While Explorer lays the screen out, as when a game takes or leaves it, it shows its taskbars many
// times and takes up to half a second to answer a hide. A transparent one is not seen meanwhile.
fn make_transparent(taskbar: HWND) {
    let style = extended_style(taskbar);
    if style & WS_EX_LAYERED.0 != 0 {
        return;
    }
    set_extended_style(taskbar, style | WS_EX_LAYERED.0);
    set_opacity(taskbar, 0);
}

fn make_opaque(taskbar: HWND) {
    let style = extended_style(taskbar);
    if style & WS_EX_LAYERED.0 == 0 {
        return;
    }
    set_opacity(taskbar, u8::MAX);
    set_extended_style(taskbar, style & !WS_EX_LAYERED.0);
}

fn extended_style(window: HWND) -> u32 {
    unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 }
}

fn set_extended_style(window: HWND, style: u32) {
    unsafe { SetWindowLongPtrW(window, GWL_EXSTYLE, style as isize) };
}

fn set_opacity(taskbar: HWND, opacity: u8) {
    let set = unsafe { SetLayeredWindowAttributes(taskbar, COLORREF(0), opacity, LWA_ALPHA) };
    if let Err(error) = set {
        log_error!("the opacity of a taskbar could not be changed: {error}");
    }
}

// Explorer's windows answer from Explorer's thread, and a hung Explorer must not hang Pane.
fn hide_async(taskbar: HWND) {
    unsafe {
        let _ = ShowWindowAsync(taskbar, SW_HIDE);
    }
}

fn is_taskbar(window: HWND) -> bool {
    is_taskbar_class(&class_name(window))
}

fn is_taskbar_class(class: &str) -> bool {
    [MAIN_CLASS, SECONDARY_CLASS].iter().any(|known| {
        class
            .encode_utf16()
            .eq(unsafe { known.as_wide() }.iter().copied())
    })
}

fn taskbars() -> Vec<HWND> {
    let mut found: Vec<HWND> = taskbar().into_iter().collect();
    let mut after = None;
    while let Ok(secondary) = unsafe { FindWindowExW(None, after, SECONDARY_CLASS, None) } {
        found.push(secondary);
        after = Some(secondary);
    }
    found
}

fn is_shown(window: HWND) -> bool {
    unsafe { IsWindowVisible(window) }.as_bool()
}

fn taskbar() -> Option<HWND> {
    unsafe { FindWindowW(MAIN_CLASS, None) }.ok()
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

fn create_marker(path: &Path) -> io::Result<()> {
    create_parent(path)?;
    fs::write(path, "")
}

fn create_parent(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(dir) => fs::create_dir_all(dir),
        None => Ok(()),
    }
}

fn saved(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

// Written aside and renamed into place: a half-written file would read as no setting at all, and
// the next start would save the hidden taskbar as the user's choice.
fn save(path: &Path, state: u32) -> io::Result<()> {
    create_parent(path)?;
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
        let path = dir.join(SETTING_FILE_NAME);

        save(&path, 3).unwrap();

        assert_eq!(saved(&path), Some(3));
        assert!(!path.with_extension("partial").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_new_setting_replaces_the_saved_one() {
        let dir = std::env::temp_dir().join(format!("pane-taskbar-again-{}", std::process::id()));
        let path = dir.join(SETTING_FILE_NAME);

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
    fn only_taskbar_classes_are_taskbars() {
        assert!(is_taskbar_class("Shell_TrayWnd"));
        assert!(is_taskbar_class("Shell_SecondaryTrayWnd"));
        assert!(!is_taskbar_class("Shell_TrayWndX"));
        assert!(!is_taskbar_class("CabinetWClass"));
    }

    #[test]
    fn shown_taskbars_are_hidden() {
        assert!(should_hide(true, false));
    }

    #[test]
    fn taskbars_marked_by_a_run_that_crashed_are_hidden_again() {
        assert!(should_hide(false, true));
    }

    #[test]
    fn taskbars_someone_else_hid_are_left_alone() {
        assert!(!should_hide(false, false));
    }

    #[test]
    fn a_marker_is_made_with_its_folder() {
        let dir = std::env::temp_dir().join(format!("pane-taskbar-mark-{}", std::process::id()));
        let marker = dir.join(HIDDEN_MARKER_FILE_NAME);

        create_marker(&marker).unwrap();
        create_marker(&marker).unwrap();

        assert!(marker.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_or_broken_file_has_no_setting() {
        let dir = std::env::temp_dir().join(format!("pane-taskbar-bad-{}", std::process::id()));
        let path = dir.join(SETTING_FILE_NAME);
        assert_eq!(saved(&path), None);

        save(&path, 0).unwrap();
        fs::write(&path, "hidden").unwrap();

        assert_eq!(saved(&path), None);
        fs::remove_dir_all(&dir).unwrap();
    }
}

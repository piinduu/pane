use std::cell::Cell;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{WM_DISPLAYCHANGE, WM_DPICHANGED, WM_NCDESTROY};

// Different from the app bar subclass, in case the same window ever gets both.
const SUBCLASS_ID: usize = 2;

thread_local! {
    static ON_CHANGE: Cell<Option<fn()>> = const { Cell::new(None) };
}

/// Calls `on_change` when Windows reports a display change to `hwnd`.
pub fn watch(hwnd: HWND, on_change: fn()) -> bool {
    ON_CHANGE.set(Some(on_change));
    unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0) }.as_bool()
}

pub fn unwatch() {
    ON_CHANGE.set(None);
}

unsafe extern "system" fn subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    match msg {
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            if let Some(on_change) = ON_CHANGE.get() {
                on_change();
            }
        }
        WM_NCDESTROY => {
            let _ = unsafe { RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID) };
        }
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

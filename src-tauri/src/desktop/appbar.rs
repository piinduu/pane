use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Shell::{
    ABE_TOP, ABM_ACTIVATE, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_WINDOWPOSCHANGED,
    APPBARDATA, DefSubclassProc, RemoveWindowSubclass, SHAppBarMessage, SetWindowSubclass,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WINDOWPOS, WM_ACTIVATE,
    WM_APP, WM_NCDESTROY, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
};

pub const CALLBACK_MESSAGE: u32 = WM_APP + 1;
const SUBCLASS_ID: usize = 1;

thread_local! {
    static DOCKED: RefCell<HashMap<usize, RECT>> = RefCell::new(HashMap::new());
}

pub fn register(hwnd: HWND) -> bool {
    let mut abd = APPBARDATA {
        uCallbackMessage: CALLBACK_MESSAGE,
        ..data(hwnd)
    };
    if unsafe { SHAppBarMessage(ABM_NEW, &mut abd) } == 0 {
        return false;
    }
    if !unsafe { SetWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID, 0) }.as_bool() {
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut data(hwnd)) };
        return false;
    }
    true
}

pub fn dock_top(hwnd: HWND, monitor: RECT, height: i32) -> windows::core::Result<()> {
    let mut abd = APPBARDATA {
        uEdge: ABE_TOP,
        rc: RECT {
            bottom: monitor.top + height,
            ..monitor
        },
        ..data(hwnd)
    };

    unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut abd) };
    abd.rc.bottom = abd.rc.top + height;
    unsafe { SHAppBarMessage(ABM_SETPOS, &mut abd) };

    let rc = abd.rc;
    DOCKED.with_borrow_mut(|docked| docked.insert(key(hwnd), rc));

    unsafe {
        SetWindowPos(
            hwnd,
            None,
            rc.left,
            rc.top,
            rc.right - rc.left,
            rc.bottom - rc.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    }
}

pub fn remove(hwnd: HWND) {
    DOCKED.with_borrow_mut(|docked| docked.remove(&key(hwnd)));
    unsafe {
        let _ = RemoveWindowSubclass(hwnd, Some(subclass_proc), SUBCLASS_ID);
        SHAppBarMessage(ABM_REMOVE, &mut data(hwnd));
    }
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
        WM_WINDOWPOSCHANGING => {
            if let Some(rc) = DOCKED.with_borrow(|docked| docked.get(&key(hwnd)).copied()) {
                let pos = unsafe { &mut *(lparam.0 as *mut WINDOWPOS) };
                if !pos.flags.contains(SWP_NOMOVE) {
                    pos.x = rc.left;
                    pos.y = rc.top;
                }
                if !pos.flags.contains(SWP_NOSIZE) {
                    pos.cx = rc.right - rc.left;
                    pos.cy = rc.bottom - rc.top;
                }
            }
        }
        WM_WINDOWPOSCHANGED => {
            unsafe { SHAppBarMessage(ABM_WINDOWPOSCHANGED, &mut data(hwnd)) };
        }
        WM_ACTIVATE => {
            unsafe { SHAppBarMessage(ABM_ACTIVATE, &mut data(hwnd)) };
        }
        WM_NCDESTROY => remove(hwnd),
        _ => {}
    }
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}

fn data(hwnd: HWND) -> APPBARDATA {
    APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        ..Default::default()
    }
}

fn key(hwnd: HWND) -> usize {
    hwnd.0 as usize
}

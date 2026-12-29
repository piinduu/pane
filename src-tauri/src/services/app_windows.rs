//! App windows: the windows that Windows would show on its taskbar, each with the app it belongs
//! to, followed through the shell's own notifications instead of polling.

use std::cell::{Cell, RefCell};
use std::io;
use std::path::Path;
use std::thread;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::{
    APPLICATION_USER_MODEL_ID_MAX_LENGTH, GetApplicationUserModelId,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DeregisterShellHookWindow, DispatchMessageW,
    EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, EnumWindows, GA_ROOT, GW_OWNER, GWL_EXSTYLE,
    GetAncestor, GetForegroundWindow, GetLastActivePopup, GetMessageW, GetShellWindow, GetWindow,
    GetWindowLongPtrW, HSHELL_HIGHBIT, HSHELL_WINDOWACTIVATED, HSHELL_WINDOWCREATED,
    HSHELL_WINDOWDESTROYED, HSHELL_WINDOWREPLACED, IsIconic, IsWindow, IsWindowVisible, KillTimer,
    MSG, OBJID_WINDOW, PostMessageW, RegisterClassW, RegisterShellHookWindow,
    RegisterWindowMessageW, SC_CLOSE, SW_MINIMIZE, SW_RESTORE, SetForegroundWindow, SetTimer,
    ShowWindowAsync, TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    WM_SYSCOMMAND, WM_TIMER, WNDCLASSW, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::{BOOL, Error, PWSTR, Result, w};

use super::com::{Com, string_property};
use super::keys;
use super::window::{class_name, is_cloaked, process_of};

/// The AppUserModelID that the taskbar gives File Explorer, whose folder windows carry none.
const EXPLORER: &str = "Microsoft.Windows.Explorer";

/// A shell notification comes in bursts (a window shows, activates and gets its AppID), and so
/// does every window of a virtual desktop when the user switches to another.
const SETTLE_MS: u32 = 100;
const SETTLE_TIMER: usize = 1;

// Activating a window that has taken over the whole screen, which the shell reports apart.
const HSHELL_RUDEAPPACTIVATED: u32 = HSHELL_WINDOWACTIVATED | HSHELL_HIGHBIT;

/// What an app is known by, for a window or for a pinned app: the taskbar groups windows by it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AppIdentity {
    pub app_id: Option<String>,
    pub program: Option<String>,
}

impl AppIdentity {
    pub fn is_same_app(&self, other: &AppIdentity) -> bool {
        if let (Some(mine), Some(its)) = (&self.app_id, &other.app_id)
            && same_text(mine, its)
        {
            return true;
        }
        // An AppID on both sides that differs is another app, even in the same program: a web app
        // runs in its browser's program but the taskbar keeps it apart.
        let comparable = self.app_id.is_none() || other.app_id.is_none();
        comparable
            && matches!((&self.program, &other.program), (Some(mine), Some(its)) if same_text(mine, its))
    }
}

/// AppIDs and paths are both case-insensitive in Windows.
pub fn same_text(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct AppWindow {
    /// The window handle as a number, since `HWND` cannot leave its thread.
    pub handle: isize,
    pub app: AppIdentity,
}

/// The app window nearest the top that is not minimized: the one Windows would give the focus to
/// if the window in front went away.
fn topmost() -> Option<HWND> {
    let own = unsafe { GetCurrentProcessId() };
    top_level_windows()
        .into_iter()
        .find(|&window| is_shown(window, own) && !unsafe { IsIconic(window) }.as_bool())
}

/// Moves the focus from `taskbar`, a hidden one, to the app window on top, or to the desktop when
/// there is none. Keys would go nowhere the user can see.
pub fn take_focus_from(taskbar: HWND) {
    let target = match topmost() {
        // The dialog it is waiting on, if any: the window itself takes no keys until that closes.
        Some(window) => unsafe { GetLastActivePopup(window) },
        None => unsafe { GetShellWindow() },
    };
    // Whatever took the focus since, such as Start, keeps it.
    if target.is_invalid() || unsafe { GetForegroundWindow() } != taskbar {
        return;
    }
    keys::claim_last_input();
    if !unsafe { SetForegroundWindow(target) }.as_bool() {
        log_error!("the focus could not be taken from the hidden taskbar");
    }
}

/// Every app window, topmost first: the first window of an app is the one it used last.
pub fn list() -> Vec<AppWindow> {
    let own = unsafe { GetCurrentProcessId() };
    top_level_windows()
        .into_iter()
        .filter_map(|window| describe(window, own))
        .collect()
}

/// Calls `on_change` on a thread of its own with the app windows, first once and then whenever
/// the list changes. Z-order alone is no change.
pub fn watch(on_change: impl Fn(Vec<AppWindow>) + Send + 'static) -> io::Result<()> {
    thread::Builder::new()
        .name("app-windows".into())
        .spawn(move || {
            if let Err(error) = run(Box::new(on_change)) {
                log_error!("app windows cannot be followed: {error}");
            }
        })?;
    Ok(())
}

/// The window in front and then its owners up the chain: a dialog in front means that the app
/// window that owns it is, and an app window can itself have an owner.
pub fn foreground_and_owners() -> Vec<isize> {
    let mut chain = Vec::new();
    let mut window = unsafe { GetForegroundWindow() };
    // A cap in case of a cycle, which Windows does not prevent.
    while !window.is_invalid() && chain.len() < 16 {
        chain.push(window.0 as isize);
        window = unsafe { GetWindow(window, GW_OWNER) }.unwrap_or_default();
    }
    chain
}

pub fn bring_to_front(handle: isize) {
    let window = HWND(handle as *mut _);
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        return;
    }
    // In front first: the restore then runs on a thread that already has the foreground, and does
    // not have to win it back from the window it was posted behind.
    if !unsafe { SetForegroundWindow(window) }.as_bool() {
        log_error!("a window could not be brought to the front");
    }
    // Async: a window that has stopped responding must not hold up the dock.
    if unsafe { IsIconic(window) }.as_bool() {
        let _ = unsafe { ShowWindowAsync(window, SW_RESTORE) };
    }
}

pub fn is_app_window_handle(handle: isize) -> bool {
    let window = HWND(handle as *mut _);
    unsafe { IsWindow(Some(window)) }.as_bool()
        && is_shown(window, unsafe { GetCurrentProcessId() })
}

/// Asks the window to close, as its close button would. The app may still ask to save first.
pub fn close(handle: isize) {
    let window = HWND(handle as *mut _);
    let close = WPARAM(SC_CLOSE as usize);
    if let Err(error) = unsafe { PostMessageW(Some(window), WM_SYSCOMMAND, close, LPARAM(0)) } {
        log_error!("a window could not be asked to close: {error}");
    }
}

pub fn minimize(handle: isize) {
    let window = HWND(handle as *mut _);
    if unsafe { IsWindow(Some(window)) }.as_bool() {
        // Minimizing activates the next window down, as the taskbar does.
        let _ = unsafe { ShowWindowAsync(window, SW_MINIMIZE) };
    }
}

fn top_level_windows() -> Vec<HWND> {
    unsafe extern "system" fn collect(window: HWND, windows: LPARAM) -> BOOL {
        let windows = unsafe { &mut *(windows.0 as *mut Vec<HWND>) };
        windows.push(window);
        true.into()
    }
    let mut windows = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut windows as isize)) };
    windows
}

fn describe(window: HWND, own_process: u32) -> Option<AppWindow> {
    if !is_shown(window, own_process) {
        return None;
    }
    let (process_id, program) = process_identity(process_of(window));
    let app = identify(
        &class_name(window),
        window_app_id(window),
        process_id,
        program,
    )?;
    Some(AppWindow {
        handle: window.0 as isize,
        app,
    })
}

fn is_shown(window: HWND, own_process: u32) -> bool {
    if !unsafe { IsWindowVisible(window) }.as_bool() {
        return false;
    }
    let ex_style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
    let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
    if !is_app_window(ex_style, owned) || is_cloaked(window) {
        return false;
    }
    let process = process_of(window);
    process != 0 && process != own_process
}

/// The taskbar's rule for which windows it shows, given a visible window that is not cloaked.
fn is_app_window(ex_style: u32, owned: bool) -> bool {
    if ex_style & WS_EX_APPWINDOW.0 != 0 {
        return true;
    }
    !owned && ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0
}

/// The app of a window with this class, AppIDs and program, or `None` if it belongs to none
/// that could be shown.
fn identify(
    class: &str,
    window_id: Option<String>,
    process_id: Option<String>,
    program: Option<String>,
) -> Option<AppIdentity> {
    // Folder windows run in the shell's own explorer.exe.
    if class == "CabinetWClass" {
        return Some(AppIdentity {
            app_id: Some(EXPLORER.to_owned()),
            program,
        });
    }
    let app_id = window_id.or(process_id);
    // The frame of a Store app gives its AppID to the window; without one it is only the host,
    // which would gather every Store app into one.
    let is_host = program.as_deref().is_some_and(|program| {
        Path::new(program)
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("ApplicationFrameHost.exe"))
    });
    if app_id.is_none() && (program.is_none() || is_host) {
        return None;
    }
    Some(AppIdentity { app_id, program })
}

fn window_app_id(window: HWND) -> Option<String> {
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(window) }.ok()?;
    string_property(&store, &PKEY_AppUserModel_ID)
}

/// The path of the program a process runs.
pub fn program_of(process: u32) -> Option<String> {
    with_process(process, program_path).flatten()
}

fn process_identity(process: u32) -> (Option<String>, Option<String>) {
    with_process(process, |handle| {
        (process_app_id(handle), program_path(handle))
    })
    .unwrap_or_default()
}

fn with_process<T>(process: u32, ask: impl FnOnce(HANDLE) -> T) -> Option<T> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) }.ok()?;
    let answer = ask(handle);
    let _ = unsafe { CloseHandle(handle) };
    Some(answer)
}

fn process_app_id(process: HANDLE) -> Option<String> {
    let mut buffer = [0u16; APPLICATION_USER_MODEL_ID_MAX_LENGTH as usize];
    let mut length = buffer.len() as u32;
    let result = unsafe {
        GetApplicationUserModelId(process, &mut length, Some(PWSTR(buffer.as_mut_ptr())))
    };
    // `length` counts the terminating null.
    (result.is_ok() && length > 1).then(|| String::from_utf16_lossy(&buffer[..length as usize - 1]))
}

fn program_path(process: HANDLE) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(&buffer[..length as usize]))
}

struct Watcher {
    on_change: Box<dyn Fn(Vec<AppWindow>)>,
    /// What was sent last, sorted so that a new z-order alone does not count as a change.
    last: Option<Vec<AppWindow>>,
}

thread_local! {
    static WATCHER: RefCell<Option<Watcher>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
}

fn run(on_change: Box<dyn Fn(Vec<AppWindow>)>) -> Result<()> {
    // The thread pumps messages, so it may be single-threaded; reading a window's AppID needs COM.
    let _com = Com::init_single_threaded()?;
    let instance = unsafe { GetModuleHandleW(None) }?;
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance.into(),
        lpszClassName: w!("PaneAppWindows"),
        ..Default::default()
    };
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err(Error::from_thread());
    }
    // A real top-level window that is never shown, because a message-only one does not hear
    // broadcasts like TaskbarCreated.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("PaneAppWindows"),
            w!(""),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )
    }?;
    WINDOW.set(window.0 as isize);
    WATCHER.set(Some(Watcher {
        on_change,
        last: None,
    }));

    if !unsafe { RegisterShellHookWindow(window) }.as_bool() {
        return Err(Error::from_thread());
    }
    // Moving to another virtual desktop cloaks the windows of the old one and uncloaks the new
    // ones, and a Store app that closes is often only cloaked. The shell hook says nothing then.
    let hook = unsafe {
        SetWinEventHook(
            EVENT_OBJECT_CLOAKED,
            EVENT_OBJECT_UNCLOAKED,
            None,
            Some(on_cloak),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        )
    };
    if hook.is_invalid() {
        log_error!("virtual desktop changes cannot be followed");
    }
    publish();

    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

fn publish() {
    let windows = list();
    let mut sorted = windows.clone();
    sorted.sort();
    WATCHER.with_borrow_mut(|watcher| {
        let Some(watcher) = watcher else {
            return;
        };
        if watcher.last.as_ref() == Some(&sorted) {
            return;
        }
        watcher.last = Some(sorted);
        (watcher.on_change)(windows);
    });
}

/// Waits for the burst to end: every call starts the wait again.
fn settle() {
    let window = HWND(WINDOW.get() as *mut _);
    if unsafe { SetTimer(Some(window), SETTLE_TIMER, SETTLE_MS, None) } == 0 {
        log_error!("a change of the app windows could not be scheduled");
    }
}

/// Whether a shell hook code can mean that the app windows changed. Activation counts because
/// some apps give a window its AppID only after it has shown.
fn is_window_change(code: u32) -> bool {
    matches!(
        code,
        HSHELL_WINDOWCREATED
            | HSHELL_WINDOWDESTROYED
            | HSHELL_WINDOWACTIVATED
            | HSHELL_RUDEAPPACTIVATED
            | HSHELL_WINDOWREPLACED
    )
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == shell_hook_message() {
        if is_window_change(wparam.0 as u32) {
            settle();
        }
        return LRESULT(0);
    }
    // A new Explorer may come with a new shell hook list.
    if message == taskbar_created_message() {
        unsafe {
            let _ = DeregisterShellHookWindow(window);
            let _ = RegisterShellHookWindow(window);
        }
        settle();
        return LRESULT(0);
    }
    if message == WM_TIMER && wparam.0 == SETTLE_TIMER {
        let _ = unsafe { KillTimer(Some(window), SETTLE_TIMER) };
        publish();
        return LRESULT(0);
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn on_cloak(
    _hook: HWINEVENTHOOK,
    _event: u32,
    window: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    let top_level =
        object == OBJID_WINDOW.0 && child == 0 && unsafe { GetAncestor(window, GA_ROOT) } == window;
    if top_level {
        settle();
    }
}

fn shell_hook_message() -> u32 {
    thread_local! {
        static MESSAGE: u32 = unsafe { RegisterWindowMessageW(w!("SHELLHOOK")) };
    }
    MESSAGE.with(|message| *message)
}

fn taskbar_created_message() -> u32 {
    thread_local! {
        static MESSAGE: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    }
    MESSAGE.with(|message| *message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::HSHELL_REDRAW;

    const CHROME: &str = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
    const SPOTIFY: &str = r"C:\Users\me\AppData\Roaming\Spotify\Spotify.exe";
    const TERMINAL: &str = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";

    fn identity(app_id: Option<&str>, program: Option<&str>) -> AppIdentity {
        AppIdentity {
            app_id: app_id.map(str::to_owned),
            program: program.map(str::to_owned),
        }
    }

    fn app(app_id: Option<&str>, program: Option<&str>) -> Option<AppIdentity> {
        Some(identity(app_id, program))
    }

    #[test]
    fn the_same_app_id_is_the_same_app() {
        let terminal = identity(Some(TERMINAL), None);

        assert!(terminal.is_same_app(&identity(Some(TERMINAL), Some(r"C:\WindowsTerminal.exe"))));
    }

    #[test]
    fn app_ids_and_programs_are_compared_without_case() {
        let chrome = identity(Some("Chrome"), Some(CHROME));
        let spotify = identity(None, Some(SPOTIFY));

        assert!(chrome.is_same_app(&identity(Some("chrome"), None)));
        assert!(spotify.is_same_app(&identity(None, Some(&SPOTIFY.to_uppercase()))));
    }

    #[test]
    fn the_same_program_is_the_same_app_when_one_side_has_no_app_id() {
        let chrome = identity(Some("Chrome"), Some(CHROME));

        assert!(identity(None, Some(SPOTIFY)).is_same_app(&identity(None, Some(SPOTIFY))));
        assert!(chrome.is_same_app(&identity(None, Some(CHROME))));
    }

    #[test]
    fn a_web_app_is_not_its_browser() {
        let chrome = identity(Some("Chrome"), Some(CHROME));

        assert!(!chrome.is_same_app(&identity(Some("Chrome._crx_abc"), Some(CHROME))));
    }

    #[test]
    fn other_programs_are_other_apps() {
        let spotify = identity(None, Some(SPOTIFY));

        assert!(!spotify.is_same_app(&identity(None, Some(CHROME))));
        assert!(!spotify.is_same_app(&identity(None, None)));
    }

    #[test]
    fn unowned_windows_are_app_windows() {
        assert!(is_app_window(0, false));
    }

    #[test]
    fn owned_windows_are_not_app_windows() {
        assert!(!is_app_window(0, true));
    }

    #[test]
    fn tool_windows_and_windows_that_take_no_focus_are_not_app_windows() {
        assert!(!is_app_window(WS_EX_TOOLWINDOW.0, false));
        assert!(!is_app_window(WS_EX_NOACTIVATE.0, false));
    }

    #[test]
    fn asking_for_the_taskbar_wins_over_everything() {
        let ex_style = WS_EX_APPWINDOW.0 | WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0;

        assert!(is_app_window(ex_style, true));
    }

    #[test]
    fn the_window_app_id_comes_before_the_process_one() {
        assert_eq!(
            identify(
                "Chrome_WidgetWin_1",
                Some("Chrome._crx_abc".into()),
                Some("Chrome".into()),
                Some(r"C:\chrome.exe".into()),
            ),
            app(Some("Chrome._crx_abc"), Some(r"C:\chrome.exe"))
        );
    }

    #[test]
    fn packaged_apps_are_known_by_their_process() {
        assert_eq!(
            identify(
                "CASCADIA_HOSTING_WINDOW_CLASS",
                None,
                Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App".into()),
                Some(r"C:\WindowsTerminal.exe".into()),
            ),
            app(
                Some("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"),
                Some(r"C:\WindowsTerminal.exe")
            )
        );
    }

    #[test]
    fn other_apps_are_known_by_their_program() {
        assert_eq!(
            identify(
                "Chrome_WidgetWin_1",
                None,
                None,
                Some(r"C:\Spotify.exe".into())
            ),
            app(None, Some(r"C:\Spotify.exe"))
        );
    }

    #[test]
    fn folder_windows_belong_to_file_explorer() {
        assert_eq!(
            identify(
                "CabinetWClass",
                None,
                None,
                Some(r"C:\Windows\explorer.exe".into())
            ),
            app(Some(EXPLORER), Some(r"C:\Windows\explorer.exe"))
        );
    }

    #[test]
    fn a_store_app_host_without_an_app_id_is_no_app() {
        let host = r"C:\Windows\System32\ApplicationFrameHost.exe";

        assert_eq!(
            identify("ApplicationFrameWindow", None, None, Some(host.into())),
            None
        );
        assert_eq!(
            identify(
                "ApplicationFrameWindow",
                Some("windows.immersivecontrolpanel_cw5n1h2txyewy!x".into()),
                None,
                Some(host.into()),
            ),
            app(
                Some("windows.immersivecontrolpanel_cw5n1h2txyewy!x"),
                Some(host)
            )
        );
    }

    #[test]
    fn a_window_with_nothing_to_go_by_is_no_app() {
        assert_eq!(identify("Unknown", None, None, None), None);
    }

    #[test]
    fn windows_coming_and_going_are_changes() {
        assert!(is_window_change(HSHELL_WINDOWCREATED));
        assert!(is_window_change(HSHELL_WINDOWDESTROYED));
        assert!(is_window_change(HSHELL_RUDEAPPACTIVATED));
    }

    #[test]
    fn title_changes_are_not_window_changes() {
        assert!(!is_window_change(HSHELL_REDRAW));
    }
}

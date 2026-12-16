use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};
use windows::Win32::Foundation::{HWND, RECT};

use super::appbar;

const HEIGHT: f64 = 32.0;
const LABEL_PREFIX: &str = "menubar-";

/// Returns the labels of the bars it destroyed.
pub fn sync(app: &AppHandle, events: appbar::Events) -> Vec<String> {
    let mut destroyed = Vec::new();
    let monitors = match app.available_monitors() {
        Ok(monitors) => monitors,
        Err(error) => {
            eprintln!("monitors could not be listed: {error}");
            return destroyed;
        }
    };
    // Windows can list no monitors for a moment during a change. The bars stay until the next
    // sync lists them again.
    if monitors.is_empty() {
        return destroyed;
    }
    let wanted: Vec<String> = monitors.iter().map(label).collect();

    for (label, window) in app.webview_windows() {
        if !label.starts_with(LABEL_PREFIX) || wanted.contains(&label) {
            continue;
        }
        match window.destroy() {
            Ok(()) => destroyed.push(label),
            Err(error) => eprintln!("{label} could not be destroyed: {error}"),
        }
    }

    for (monitor, label) in monitors.iter().zip(wanted) {
        let result = match app.get_webview_window(&label) {
            Some(window) => window.hwnd().map(|hwnd| place(hwnd, &label, monitor)),
            None => create(app, &label, monitor, events),
        };
        if let Err(error) = result {
            eprintln!("{label} could not be set up: {error}");
        }
    }
    destroyed
}

pub fn all(app: &AppHandle) -> impl Iterator<Item = (String, WebviewWindow)> {
    app.webview_windows()
        .into_iter()
        .filter(|(label, _)| label.starts_with(LABEL_PREFIX))
}

pub fn unregister_all(app: &AppHandle) {
    for (_, window) in all(app) {
        if let Ok(hwnd) = window.hwnd() {
            appbar::remove(hwnd);
        }
    }
}

fn create(
    app: &AppHandle,
    label: &str,
    monitor: &Monitor,
    events: appbar::Events,
) -> tauri::Result<()> {
    // Created on its own monitor, so that docking it there does not move it across a DPI change
    // (WM_DPICHANGED would start a whole new sync). The builder only takes logical values, and
    // tao picks the monitor whose own scale turns them back into that monitor's origin.
    let scale = monitor.scale_factor();
    let position = monitor.position().to_logical::<f64>(scale);
    let width = monitor.size().to_logical::<f64>(scale).width;

    let window = WebviewWindowBuilder::new(app, label, WebviewUrl::App("menubar.html".into()))
        .title("Pane menu bar")
        .position(position.x, position.y)
        .inner_size(width, HEIGHT)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .focusable(false)
        .visible(false)
        .additional_browser_args(super::BROWSER_ARGS)
        .build()?;

    let result = window.hwnd().and_then(|hwnd| {
        if !appbar::register(hwnd, events) {
            eprintln!("{label} could not be registered as an AppBar");
        }
        place(hwnd, label, monitor);
        window.show()
    });
    // A half-built bar would be reused as is by every later sync, so remove it to retry instead.
    if result.is_err() {
        let _ = window.destroy();
    }
    result
}

fn place(hwnd: HWND, label: &str, monitor: &Monitor) {
    if let Err(error) = appbar::dock_top(
        hwnd,
        monitor_rect(*monitor.position(), *monitor.size()),
        bar_height(monitor.scale_factor()),
    ) {
        eprintln!("{label} could not be placed: {error}");
    }
}

fn label(monitor: &Monitor) -> String {
    label_for(monitor.name().map(String::as_str), *monitor.position())
}

fn label_for(device: Option<&str>, position: PhysicalPosition<i32>) -> String {
    let id = match device {
        Some(device) => device.chars().filter(char::is_ascii_alphanumeric).collect(),
        None => format!("{}_{}", position.x, position.y),
    };
    format!("{LABEL_PREFIX}{id}")
}

fn monitor_rect(position: PhysicalPosition<i32>, size: PhysicalSize<u32>) -> RECT {
    RECT {
        left: position.x,
        top: position.y,
        right: position.x + size.width as i32,
        bottom: position.y + size.height as i32,
    }
}

fn bar_height(scale_factor: f64) -> i32 {
    (HEIGHT * scale_factor).round() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_comes_from_the_monitor_device_name() {
        let label = label_for(Some(r"\\.\DISPLAY2"), PhysicalPosition::new(-1920, 0));

        assert_eq!(label, "menubar-DISPLAY2");
    }

    #[test]
    fn label_falls_back_to_the_monitor_position() {
        let label = label_for(None, PhysicalPosition::new(-1920, 0));

        assert_eq!(label, "menubar--1920_0");
    }

    #[test]
    fn monitor_rect_covers_the_whole_monitor() {
        let rect = monitor_rect(PhysicalPosition::new(0, 0), PhysicalSize::new(1920, 1080));

        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (0, 0, 1920, 1080)
        );
    }

    #[test]
    fn monitor_rect_keeps_negative_origin_of_secondary_monitors() {
        let rect = monitor_rect(
            PhysicalPosition::new(-2560, 0),
            PhysicalSize::new(2560, 1440),
        );

        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (-2560, 0, 0, 1440)
        );
    }

    #[test]
    fn bar_height_scales_with_dpi() {
        assert_eq!(bar_height(1.0), 32);
        assert_eq!(bar_height(1.25), 40);
        assert_eq!(bar_height(1.5), 48);
    }

    #[test]
    fn bar_height_rounds_fractional_pixels() {
        assert_eq!(bar_height(1.1), 35);
    }
}

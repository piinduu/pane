use tauri::{
    AppHandle, Manager, Monitor, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder,
};
use windows::Win32::Foundation::RECT;

use super::appbar;

const HEIGHT: f64 = 32.0;
const LABEL_PREFIX: &str = "menubar-";

pub fn create_all(app: &AppHandle) -> tauri::Result<()> {
    for (index, monitor) in app.available_monitors()?.iter().enumerate() {
        if let Err(error) = create(app, index, monitor) {
            destroy_all(app);
            return Err(error);
        }
    }
    Ok(())
}

pub fn destroy_all(app: &AppHandle) {
    for (label, window) in app.webview_windows() {
        if !label.starts_with(LABEL_PREFIX) {
            continue;
        }
        if let Ok(hwnd) = window.hwnd() {
            appbar::remove(hwnd);
        }
    }
}

fn create(app: &AppHandle, index: usize, monitor: &Monitor) -> tauri::Result<()> {
    let window = WebviewWindowBuilder::new(
        app,
        format!("{LABEL_PREFIX}{index}"),
        WebviewUrl::App("menubar.html".into()),
    )
    .title("Pane menu bar")
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focused(false)
    .focusable(false)
    .visible(false)
    .build()?;

    let hwnd = window.hwnd()?;
    if !appbar::register(hwnd, super::on_fullscreen_changed) {
        eprintln!("{} could not be registered as an AppBar", window.label());
    }

    if let Err(error) = appbar::dock_top(
        hwnd,
        monitor_rect(*monitor.position(), *monitor.size()),
        bar_height(monitor.scale_factor()),
    ) {
        eprintln!("{} could not be placed: {error}", window.label());
    }

    window.show()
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

use tauri::{Monitor, PhysicalPosition, PhysicalSize};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};

pub fn of(window: HWND) -> HMONITOR {
    unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) }
}

pub fn rect(monitor: HMONITOR) -> Option<RECT> {
    info(monitor).map(|info| info.rcMonitor)
}

/// What the app bars leave free of a monitor.
pub fn work_area(monitor: HMONITOR) -> Option<RECT> {
    info(monitor).map(|info| info.rcWork)
}

fn info(monitor: HMONITOR) -> Option<MONITORINFO> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info)
}

/// The whole area of a monitor that Tauri listed, in physical pixels.
pub fn rect_of(monitor: &Monitor) -> RECT {
    rect_from(*monitor.position(), *monitor.size())
}

pub fn rect_from(position: PhysicalPosition<i32>, size: PhysicalSize<u32>) -> RECT {
    RECT {
        left: position.x,
        top: position.y,
        right: position.x + size.width as i32,
        bottom: position.y + size.height as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_covers_the_whole_monitor() {
        let rect = rect_from(PhysicalPosition::new(0, 0), PhysicalSize::new(1920, 1080));

        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (0, 0, 1920, 1080)
        );
    }

    #[test]
    fn rect_keeps_negative_origin_of_secondary_monitors() {
        let rect = rect_from(
            PhysicalPosition::new(-2560, 0),
            PhysicalSize::new(2560, 1440),
        );

        assert_eq!(
            (rect.left, rect.top, rect.right, rect.bottom),
            (-2560, 0, 0, 1440)
        );
    }
}

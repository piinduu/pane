//! Input Pane makes for the user, for what Windows does only in answer to it.

use std::mem::size_of;

use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
    SendInput, VIRTUAL_KEY, VK_LWIN,
};

/// Unassigned, so pressing it does nothing but stop a lone Windows key from opening Start. The
/// same key AutoHotkey uses for this.
const MASK_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

/// Presses Windows + `key`, as if the user had. Windows drops the keys without saying so while a
/// window that runs as administrator is in front, and a game in front can swallow them.
pub fn press_with_windows_key(key: VIRTUAL_KEY) {
    let inputs = chord(key);
    let sent = send(&inputs);
    if sent != inputs.len() {
        log_error!("Windows + {} could not be pressed", key.0);
        // A key left down would turn every later key into a shortcut.
        send(&release(key, sent));
    }
}

/// Presses `key` alone, as if the user had. Whether Windows took it.
pub fn press(key: VIRTUAL_KEY) -> bool {
    let inputs = [
        keyboard(key, KEYBD_EVENT_FLAGS(0)),
        keyboard(key, KEYEVENTF_KEYUP),
    ];
    send(&inputs) == inputs.len()
}

/// Moves the mouse by nothing. Windows lets only the process behind the last input choose the window
/// in front, and this makes it Pane without any app noticing.
pub fn claim_last_input() {
    send(&[INPUT {
        r#type: INPUT_MOUSE,
        ..Default::default()
    }]);
}

fn send(inputs: &[INPUT]) -> usize {
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) as usize }
}

fn chord(key: VIRTUAL_KEY) -> [INPUT; 4] {
    [
        keyboard(VK_LWIN, KEYBD_EVENT_FLAGS(0)),
        keyboard(key, KEYBD_EVENT_FLAGS(0)),
        keyboard(key, KEYEVENTF_KEYUP),
        keyboard(VK_LWIN, KEYEVENTF_KEYUP),
    ]
}

/// Lets go of what the first `sent` inputs of the chord left down.
fn release(key: VIRTUAL_KEY, sent: usize) -> Vec<INPUT> {
    match sent {
        1 => vec![
            keyboard(MASK_KEY, KEYBD_EVENT_FLAGS(0)),
            keyboard(MASK_KEY, KEYEVENTF_KEYUP),
            keyboard(VK_LWIN, KEYEVENTF_KEYUP),
        ],
        2 => vec![
            keyboard(key, KEYEVENTF_KEYUP),
            keyboard(VK_LWIN, KEYEVENTF_KEYUP),
        ],
        3 => vec![keyboard(VK_LWIN, KEYEVENTF_KEYUP)],
        _ => Vec::new(),
    }
}

fn keyboard(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_N;

    use super::*;

    fn keys(inputs: &[INPUT]) -> Vec<(VIRTUAL_KEY, bool)> {
        inputs
            .iter()
            .map(|input| {
                let key = unsafe { input.Anonymous.ki };
                (key.wVk, key.dwFlags.contains(KEYEVENTF_KEYUP))
            })
            .collect()
    }

    #[test]
    fn the_windows_key_wraps_the_other_key() {
        assert_eq!(
            keys(&chord(VK_N)),
            [
                (VK_LWIN, false),
                (VK_N, false),
                (VK_N, true),
                (VK_LWIN, true),
            ]
        );
    }

    #[test]
    fn a_chord_cut_short_lets_go_of_what_is_down() {
        assert_eq!(keys(&release(VK_N, 0)), []);
        assert_eq!(keys(&release(VK_N, 2)), [(VK_N, true), (VK_LWIN, true)]);
        assert_eq!(keys(&release(VK_N, 3)), [(VK_LWIN, true)]);
        assert_eq!(keys(&release(VK_N, 4)), []);
    }

    #[test]
    fn a_lone_windows_key_is_masked_so_start_stays_closed() {
        assert_eq!(
            keys(&release(VK_N, 1)),
            [(MASK_KEY, false), (MASK_KEY, true), (VK_LWIN, true)]
        );
    }
}

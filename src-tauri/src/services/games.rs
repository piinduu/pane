//! Which programs are games, by the list that Windows itself keeps for the Game Bar.

use std::path::Path;

use windows::Win32::Foundation::{ERROR_SUCCESS, HWND};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
    RegOpenKeyExW,
};
use windows::core::{PCWSTR, PWSTR, w};

use super::app_windows::{program_of, same_text};
use super::window::process_of;

// Not documented, but it has been there since Windows 10: one key for each game that has run, also
// for the ones the user marks as a game in the Game Bar.
const GAMES_KEY: PCWSTR = w!(r"System\GameConfigStore\Children");
const PROGRAM_VALUE: PCWSTR = w!("MatchedExeFullPath");

pub fn is_game(window: HWND) -> bool {
    program_of(process_of(window))
        .is_some_and(|program| !is_launcher(&program) && is_listed(GAMES_KEY, &program))
}

// Windows lists some launchers as games too, but nobody is playing while one is in front.
fn is_launcher(program: &str) -> bool {
    let name = Path::new(program)
        .file_stem()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    // Not every "client": some games are called that.
    name.ends_with("launcher") || name == "leagueclientux"
}

// Read every time: a game that runs for the first time joins the list while Pane is running.
fn is_listed(list: PCWSTR, program: &str) -> bool {
    let mut key = HKEY::default();
    let opened = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, list, None, KEY_READ, &mut key) };
    if opened != ERROR_SUCCESS {
        return false;
    }
    let listed = (0..)
        .map_while(|index| child_name(key, index))
        .filter_map(|child| child_program(key, &child))
        .any(|listed| same_text(&listed, program));
    let _ = unsafe { RegCloseKey(key) };
    listed
}

/// The name of a key inside `key`, null included, or `None` past the last one.
fn child_name(key: HKEY, index: u32) -> Option<Vec<u16>> {
    // The longest name a key can have.
    let mut name = [0u16; 256];
    let mut length = name.len() as u32;
    let result = unsafe {
        RegEnumKeyExW(
            key,
            index,
            Some(PWSTR(name.as_mut_ptr())),
            &mut length,
            None,
            None,
            None,
            None,
        )
    };
    (result == ERROR_SUCCESS).then(|| name[..=length as usize].to_vec())
}

fn child_program(key: HKEY, child: &[u16]) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            key,
            PCWSTR(child.as_ptr()),
            PROGRAM_VALUE,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    // `size` is in bytes and counts the terminating null.
    let length = (size as usize / size_of::<u16>()).saturating_sub(1);
    (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buffer[..length]))
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::Registry::{REG_SZ, RegDeleteTreeW, RegSetKeyValueW};
    use windows::core::HSTRING;

    use super::*;

    const GAME: &str = r"D:\Games\Watch_Dogs\bin\watch_dogs.exe";

    fn add(list: &str, child: &str, value: PCWSTR, text: &str) {
        let key = HSTRING::from(format!(r"{list}\{child}"));
        let text = HSTRING::from(text);
        let size = (text.len() + 1) * size_of::<u16>();
        let result = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &key,
                value,
                REG_SZ.0,
                Some(text.as_ptr().cast()),
                size as u32,
            )
        };
        assert_eq!(result, ERROR_SUCCESS);
    }

    #[test]
    fn a_program_is_a_game_when_windows_lists_it() {
        let list = format!(r"Software\pane-games-{}", std::process::id());
        // Some entries only have the folder of the game.
        add(&list, "a", w!("ExeParentDirectory"), "Other");
        add(&list, "b", PROGRAM_VALUE, GAME);
        let key = HSTRING::from(&list);

        let same = is_listed(PCWSTR(key.as_ptr()), &GAME.to_uppercase());
        let other = is_listed(PCWSTR(key.as_ptr()), r"C:\Windows\explorer.exe");

        let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &key) };
        assert!(same);
        assert!(!other);
    }

    #[test]
    fn launchers_are_not_games() {
        assert!(is_launcher(r"C:\Games\Devil May Cry\dmcLauncher.exe"));
        assert!(is_launcher(
            r"C:\Games\League of Legends\LeagueClientUx.exe"
        ));
    }

    #[test]
    fn a_game_in_the_folder_of_its_launcher_is_not_a_launcher() {
        assert!(!is_launcher(r"C:\Launcher\Game\League of Legends.exe"));
        assert!(!is_launcher(r"C:\Games\Client-Win64-Shipping.exe"));
        assert!(!is_launcher(GAME));
    }

    #[test]
    fn nothing_is_a_game_without_the_list() {
        assert!(!is_listed(w!(r"Software\pane-games-none"), GAME));
    }
}

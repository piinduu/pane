//! The user's settings: `config.toml` in Pane's folder under `%APPDATA%`, edited by hand.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::thread;
use std::time::Duration;

use serde::Deserialize;
use windows::Win32::Foundation::WAIT_OBJECT_0;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FindFirstChangeNotificationW,
    FindNextChangeNotification,
};
use windows::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows::core::HSTRING;

pub const FILE_NAME: &str = "config.toml";

/// Editors save in several writes, some through a temporary file that is renamed.
const SETTLE: Duration = Duration::from_millis(200);

/// Written on first start, so that the dock has something in it and the user a file to edit.
const DEFAULT: &str = r#"# Pane settings. Changes apply as soon as the file is saved.

# Apps pinned to the dock, from left to right. `app` is either the AppID of an app in the Start
# menu (`Get-StartApps` in PowerShell lists them) or the path to a program or a shortcut.
# The dock finds the windows of an app by its AppID or its program, so pin the program itself and
# not a launcher that starts another one (like Discord's `Update.exe`), or it shows up twice.
# `name` is optional and replaces the name that Windows gives the app. `icon` is optional too: a
# picture (.png, .jpg, .ico) or a program whose icon to show instead of the app's own. A relative
# path starts at the folder of this file, so `icon = "icons/spotify.png"` works.

[[dock.apps]]
app = "Microsoft.Windows.Explorer"

[[dock.apps]]
app = "MSEdge"

[[dock.apps]]
app = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"

[[dock.apps]]
app = "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"
"#;

// Unknown keys are allowed at the top levels, so a file written for a newer Pane still loads.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Config {
    pub dock: Dock,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Dock {
    pub apps: Vec<PinnedApp>,
}

// Strict here: a misspelt `name` would otherwise be ignored without a word.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedApp {
    pub app: String,
    pub name: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Parse(toml::de::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "{error}"),
            Self::Parse(error) => write!(f, "{error}"),
        }
    }
}

/// Reads the file at `path`, writing the default one first if there is none.
pub fn load(path: &Path) -> Result<Config, Error> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            write_default(path).map_err(Error::Io)?;
            DEFAULT.to_owned()
        }
        Err(error) => return Err(Error::Io(error)),
    };
    parse(&text)
}

fn write_default(path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, DEFAULT)
}

fn parse(text: &str) -> Result<Config, Error> {
    toml::from_str(text).map_err(Error::Parse)
}

/// Calls `on_change` on its own thread whenever something in `dir` is written, renamed, created
/// or deleted. `dir` must exist.
pub fn watch(dir: &Path, on_change: impl Fn() + Send + 'static) -> io::Result<()> {
    let dir = HSTRING::from(dir);
    thread::Builder::new()
        .name("config-watch".into())
        .spawn(move || {
            if let Err(error) = watch_dir(&dir, on_change) {
                eprintln!("the settings file cannot be watched: {error}");
            }
        })
        .map(|_| ())
}

fn watch_dir(dir: &HSTRING, on_change: impl Fn()) -> windows::core::Result<()> {
    // Lives as long as the thread, which is the whole app.
    let change = unsafe {
        FindFirstChangeNotificationW(
            dir,
            false,
            FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE,
        )
    }?;
    loop {
        if unsafe { WaitForSingleObject(change, INFINITE) } != WAIT_OBJECT_0 {
            return Err(windows::core::Error::from_thread());
        }
        // Waits until the burst of one save is over, so the file is read once and whole.
        loop {
            unsafe { FindNextChangeNotification(change) }?;
            if unsafe { WaitForSingleObject(change, SETTLE.as_millis() as u32) } != WAIT_OBJECT_0 {
                break;
            }
        }
        on_change();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned(app: &str) -> PinnedApp {
        PinnedApp {
            app: app.into(),
            name: None,
            icon: None,
        }
    }

    #[test]
    fn default_file_pins_the_basic_apps() {
        let config = parse(DEFAULT).unwrap();

        let apps: Vec<&str> = config.dock.apps.iter().map(|a| a.app.as_str()).collect();
        assert_eq!(
            apps,
            [
                "Microsoft.Windows.Explorer",
                "MSEdge",
                "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
                "windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
            ]
        );
    }

    #[test]
    fn empty_file_has_an_empty_dock() {
        assert_eq!(parse("").unwrap(), Config::default());
    }

    #[test]
    fn apps_can_be_paths_and_have_their_own_name_and_icon() {
        let config = parse(
            r#"
            [[dock.apps]]
            app = 'C:\Program Files\App\app.exe'
            name = "My app"
            icon = "icons/app.png"
            "#,
        )
        .unwrap();

        assert_eq!(
            config.dock.apps,
            [PinnedApp {
                app: r"C:\Program Files\App\app.exe".into(),
                name: Some("My app".into()),
                icon: Some("icons/app.png".into()),
            }]
        );
    }

    #[test]
    fn unknown_sections_are_ignored() {
        let config = parse(
            r#"
            [theme]
            accent = "blue"

            [[dock.apps]]
            app = "MSEdge"
            "#,
        )
        .unwrap();

        assert_eq!(config.dock.apps, [pinned("MSEdge")]);
    }

    #[test]
    fn misspelt_app_keys_are_errors() {
        let result = parse(
            r#"
            [[dock.apps]]
            app = "MSEdge"
            nmae = "Edge"
            "#,
        );

        assert!(matches!(result, Err(Error::Parse(_))));
    }

    #[test]
    fn load_writes_the_default_file_when_there_is_none() {
        let dir = std::env::temp_dir().join(format!("pane-config-test-{}", std::process::id()));
        let path = dir.join(FILE_NAME);
        let _ = fs::remove_dir_all(&dir);

        let config = load(&path).unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), DEFAULT);
        assert_eq!(config, parse(DEFAULT).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }
}

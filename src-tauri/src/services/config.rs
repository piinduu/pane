//! The user's settings: `config.toml` in Pane's folder under `%APPDATA%`, edited by hand.

use std::fmt;
use std::fs;
use std::io;
use std::path::Path;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use ts_rs::TS;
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

[general]
# Start Pane when you sign in. Turning it off removes the scheduled task that does it.
autostart = true
# Hide the menu bar and the dock on a monitor with a fullscreen app or a game, also when the game
# runs in a window. The dock moves to another monitor if there is one.
hide_in_fullscreen = true
# "pane" draws Pane's dock and hides the Windows taskbar. "windows" leaves the taskbar as it is and
# draws no dock; the menu bar stays.
shell = "pane"

[menubar]
# What the menu bar shows to the right, from left to right. The clock is always last.
# Keep "music" before the icons that have a fixed width: its width changes with the song.
# Choose from: "hidden-icons", "music", "network", "volume", "battery", "control-center".
widgets = ["hidden-icons", "music", "network", "volume", "battery", "control-center"]

[theme]
# "auto" draws glass from the wallpaper unless Windows has transparency off or energy saver on.
# "off" always draws solid bars and panels.
glass = "auto"

[dock]
# How big the dock is drawn, on top of the size that Pane picks from the height of the monitor.
# Between 0.5 and 1.5.
size = 1.0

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

// Unknown sections are allowed, so a file written for a newer Pane still loads. Unknown keys
// inside a section are errors: a misspelt key would otherwise be taken for the default.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub dock: Dock,
    pub menubar: Menubar,
    pub theme: Theme,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct General {
    pub autostart: bool,
    pub hide_in_fullscreen: bool,
    pub shell: Shell,
}

impl Default for General {
    fn default() -> Self {
        Self {
            autostart: true,
            hide_in_fullscreen: true,
            shell: Shell::default(),
        }
    }
}

/// What the bottom of the screen is left to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shell {
    /// Pane's dock, with the Windows taskbar hidden.
    #[default]
    Pane,
    /// The Windows taskbar, with no dock.
    Windows,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Dock {
    pub apps: Vec<PinnedApp>,
    pub size: f64,
}

impl Default for Dock {
    fn default() -> Self {
        Self {
            apps: Vec::new(),
            size: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Menubar {
    pub widgets: Vec<Widget>,
}

impl Default for Menubar {
    fn default() -> Self {
        Self {
            widgets: vec![
                Widget::HiddenIcons,
                Widget::Music,
                Widget::Network,
                Widget::Volume,
                Widget::Battery,
                Widget::ControlCenter,
            ],
        }
    }
}

/// A widget of the menu bar, other than the clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export, rename_all = "kebab-case")]
pub enum Widget {
    HiddenIcons,
    Music,
    Network,
    Volume,
    Battery,
    ControlCenter,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Theme {
    pub glass: Glass,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Glass {
    /// Glass unless Windows turns transparency off or energy saver on.
    #[default]
    Auto,
    Off,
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

pub fn parse(text: &str) -> Result<Config, Error> {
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
                log_error!("the settings file cannot be watched: {error}");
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
            [future]
            accent = "blue"

            [[dock.apps]]
            app = "MSEdge"
            "#,
        )
        .unwrap();

        assert_eq!(config.dock.apps, [pinned("MSEdge")]);
    }

    #[test]
    fn a_file_without_settings_keeps_everything_on() {
        let config = parse("").unwrap();

        assert!(config.general.autostart);
        assert!(config.general.hide_in_fullscreen);
        assert_eq!(config.general.shell, Shell::Pane);
        assert_eq!(config.dock.size, 1.0);
        assert_eq!(config.menubar.widgets.len(), 6);
        assert_eq!(config.theme.glass, Glass::Auto);
    }

    #[test]
    fn the_default_file_changes_nothing_from_having_no_file() {
        let written = parse(DEFAULT).unwrap();
        let none = parse("").unwrap();

        assert_eq!(written.general, none.general);
        assert_eq!(written.menubar, none.menubar);
        assert_eq!(written.theme, none.theme);
        assert_eq!(written.dock.size, none.dock.size);
    }

    #[test]
    fn settings_can_be_changed_one_at_a_time() {
        let config = parse(
            r#"
            [general]
            autostart = false

            [dock]
            size = 0.8

            [menubar]
            widgets = ["volume", "music"]

            [theme]
            glass = "off"
            "#,
        )
        .unwrap();

        assert!(!config.general.autostart);
        assert!(config.general.hide_in_fullscreen);
        assert_eq!(config.dock.size, 0.8);
        assert_eq!(config.menubar.widgets, [Widget::Volume, Widget::Music]);
        assert_eq!(config.theme.glass, Glass::Off);
    }

    #[test]
    fn the_shell_can_be_left_to_windows() {
        let config = parse("[general]\nshell = \"windows\"").unwrap();

        assert_eq!(config.general.shell, Shell::Windows);
    }

    #[test]
    fn a_shell_that_does_not_exist_is_an_error() {
        let result = parse("[general]\nshell = \"dock\"");

        assert!(matches!(result, Err(Error::Parse(_))));
    }

    #[test]
    fn a_widget_that_does_not_exist_is_an_error() {
        let result = parse(
            r#"
            [menubar]
            widgets = ["volume", "weather"]
            "#,
        );

        assert!(matches!(result, Err(Error::Parse(_))));
    }

    #[test]
    fn a_misspelt_key_in_a_section_is_an_error() {
        for text in [
            "[general]\nautostrat = false",
            "[general]\nhide_in_fullscren = false",
            "[dock]\nsise = 0.8",
            "[menubar]\nwidget = []",
            "[theme]\nglas = \"off\"",
        ] {
            assert!(matches!(parse(text), Err(Error::Parse(_))), "{text}");
        }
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

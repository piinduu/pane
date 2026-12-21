//! What the user chose in `config.toml` besides the pinned apps, read again whenever the file
//! changes. The apps have their own watch in `apps.rs`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;

use serde::Serialize;
use ts_rs::TS;

use super::config::{self, Config, Glass, Widget};

/// The settings that Pane acts on.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub autostart: bool,
    pub hide_in_fullscreen: bool,
    pub dock_size: f64,
    pub widgets: Vec<Widget>,
    pub glass: Glass,
}

impl From<&Config> for Settings {
    fn from(config: &Config) -> Self {
        Self {
            autostart: config.general.autostart,
            hide_in_fullscreen: config.general.hide_in_fullscreen,
            dock_size: config.dock.size,
            widgets: config.menubar.widgets.clone(),
            glass: config.theme.glass,
        }
    }
}

/// What the pages need to know: the rest is done by Rust.
#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct PageSettings {
    /// Whether the user lets Pane draw glass. Windows can still turn it off.
    pub glass: bool,
    /// The widgets of the menu bar before the clock, from left to right.
    pub widgets: Vec<Widget>,
}

impl Settings {
    pub fn page(&self) -> PageSettings {
        PageSettings {
            glass: self.glass == Glass::Auto,
            widgets: self.once_each_widget(),
        }
    }

    /// A widget listed twice is shown where it first appears.
    fn once_each_widget(&self) -> Vec<Widget> {
        let mut widgets = Vec::with_capacity(self.widgets.len());
        for widget in &self.widgets {
            if !widgets.contains(widget) {
                widgets.push(*widget);
            }
        }
        widgets
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self::from(&Config::default())
    }
}

/// Follows `config.toml` for as long as it lives, on a thread of its own.
pub struct SettingsWatch {
    current: Arc<Mutex<Settings>>,
}

impl SettingsWatch {
    /// Reads the file now, so that the first settings are there when this returns, and again
    /// after every change. `on_change` gets the settings the first time, on the caller's thread,
    /// and whenever they differ from the last, on the watch's. A file that cannot be read leaves
    /// the last settings in place, or the defaults at the start.
    pub fn start(path: PathBuf, on_change: impl Fn(Settings) + Send + 'static) -> io::Result<Self> {
        let dir = path.parent().map(PathBuf::from).unwrap_or_default();
        // The apps watch writes the default file, but it may not have by now.
        fs::create_dir_all(&dir)?;
        let (sender, receiver) = mpsc::channel();
        // Before the first read, so that a save in between is not lost.
        config::watch(&dir, move || {
            let _ = sender.send(());
        })?;

        let first = read_settings(&path).unwrap_or_else(|error| {
            eprintln!("{} could not be read: {error}", path.display());
            Settings::default()
        });
        let current = Arc::new(Mutex::new(first.clone()));
        on_change(first.clone());

        let shared = current.clone();
        thread::Builder::new()
            .name("settings".into())
            .spawn(move || run(&path, &receiver, first, &shared, &on_change))?;
        Ok(Self { current })
    }

    pub fn current(&self) -> Settings {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

fn run(
    path: &Path,
    changes: &mpsc::Receiver<()>,
    mut last: Settings,
    shared: &Mutex<Settings>,
    on_change: &impl Fn(Settings),
) {
    while changes.recv().is_ok() {
        // One save can come as several changes.
        while changes.try_recv().is_ok() {}
        match read_settings(path) {
            Ok(settings) if settings != last => {
                *shared.lock().unwrap_or_else(PoisonError::into_inner) = settings.clone();
                last = settings.clone();
                on_change(settings);
            }
            Ok(_) => {}
            // A mistake while editing keeps what was there.
            Err(error) => eprintln!("{} could not be read: {error}", path.display()),
        }
    }
}

fn read_settings(path: &Path) -> Result<Settings, config::Error> {
    read(path).map(|config| Settings::from(&config))
}

/// The file at `path`, or the defaults if there is none yet.
fn read(path: &Path) -> Result<Config, config::Error> {
    match fs::read_to_string(path) {
        Ok(text) => config::parse(&text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
        Err(error) => Err(config::Error::Io(error)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(text: &str) -> Settings {
        Settings::from(&config::parse(text).unwrap())
    }

    #[test]
    fn the_page_gets_glass_unless_the_user_turned_it_off() {
        assert!(settings("").page().glass);
        assert!(!settings("[theme]\nglass = \"off\"").page().glass);
    }

    #[test]
    fn the_page_gets_the_widgets_in_the_order_of_the_file() {
        let page = settings("[menubar]\nwidgets = [\"battery\", \"music\"]").page();

        assert_eq!(page.widgets, [Widget::Battery, Widget::Music]);
    }

    #[test]
    fn a_widget_listed_twice_is_shown_once() {
        let page = settings("[menubar]\nwidgets = [\"music\", \"battery\", \"music\"]").page();

        assert_eq!(page.widgets, [Widget::Music, Widget::Battery]);
    }

    #[test]
    fn a_missing_file_is_the_defaults() {
        let path = std::env::temp_dir().join(format!("pane-settings-none-{}", std::process::id()));

        let settings = read_settings(&path).unwrap();

        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn a_file_that_does_not_parse_is_an_error() {
        let path = std::env::temp_dir().join(format!("pane-settings-bad-{}", std::process::id()));
        fs::write(&path, "general = [").unwrap();

        let result = read(&path);

        let _ = fs::remove_file(&path);
        assert!(result.is_err());
    }
}

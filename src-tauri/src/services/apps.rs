//! The apps pinned to the dock, kept up to date with the settings file and the dock's scale.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use serde::Serialize;
use ts_rs::TS;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::com::Com;
use super::config::{self, Config, PinnedApp};
use super::shell::{self, App};

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DockApp {
    /// What the settings file calls the app, which is also what launches it.
    pub id: String,
    pub name: String,
    /// PNG data URL, as many pixels square as the dock's icons take on screen. Null if the shell
    /// has none for the app.
    pub icon: Option<String>,
}

enum Message {
    Reload,
    IconSize(u32),
}

/// Follows the settings file for the rest of the app's life.
pub struct AppsWatch {
    sender: Sender<Message>,
    current: Arc<Mutex<Option<Vec<DockApp>>>>,
}

impl AppsWatch {
    /// Reads the settings at `path` and the icons at `icon_size` pixels. `on_change` runs on the
    /// watch's own thread, first once the apps have been read and then after every change.
    pub fn start(
        path: PathBuf,
        icon_size: u32,
        on_change: impl Fn(Vec<DockApp>) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let current = Arc::new(Mutex::new(None));
        let watch = Watch {
            path,
            icon_size,
            sender: sender.clone(),
            receiver,
            current: Arc::clone(&current),
            on_change: Box::new(on_change),
        };
        let _ = sender.send(Message::Reload);
        thread::Builder::new().name("apps".into()).spawn(move || {
            if let Err(error) = watch.run() {
                eprintln!("the pinned apps cannot be read: {error}");
            }
        })?;
        Ok(Self { sender, current })
    }

    /// `None` until the apps have been read for the first time.
    pub fn current(&self) -> Option<Vec<DockApp>> {
        self.current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Reads the icons again at `size` pixels, if that is a new size.
    pub fn set_icon_size(&self, size: u32) {
        let _ = self.sender.send(Message::IconSize(size));
    }

    /// Launches a pinned app on a thread of its own, so a slow start or an error dialog from the
    /// shell holds nothing up. Returns `false` if no pinned app has that id.
    pub fn launch(&self, id: &str) -> bool {
        let pinned = self
            .current
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|apps| apps.iter().any(|app| app.id == id));
        if !pinned {
            return false;
        }
        // Pane is never the foreground app (its windows take no focus), but the click that got
        // here was the last input, which lets it pass the right to come to the front on.
        // Without this the new window can open behind the others.
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        let app = id.to_owned();
        let spawned = thread::Builder::new().name("launch".into()).spawn(move || {
            let launched = Com::init_single_threaded().and_then(|_com| App::find(&app)?.launch());
            if let Err(error) = launched {
                eprintln!("{app} could not be launched: {error}");
            }
        });
        if let Err(error) = spawned {
            eprintln!("{id} could not be launched: {error}");
        }
        true
    }
}

struct Watch {
    path: PathBuf,
    icon_size: u32,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    current: Arc<Mutex<Option<Vec<DockApp>>>>,
    on_change: Box<dyn Fn(Vec<DockApp>) + Send>,
}

impl Watch {
    fn run(mut self) -> windows::core::Result<()> {
        let _com = Com::init().inspect_err(|_| {
            // The page waits for a first list before it lays the dock out at all.
            self.publish(Vec::new());
        })?;
        let mut config: Option<Config> = None;
        let mut watching = false;

        while let Ok(first) = self.receiver.recv() {
            let mut reload = false;
            let mut icon_size = self.icon_size;
            // A burst of messages (a save and a scale change) is read as one.
            for message in std::iter::once(first).chain(self.receiver.try_iter()) {
                match message {
                    Message::Reload => reload = true,
                    Message::IconSize(size) => icon_size = size,
                }
            }

            let mut changed = icon_size != self.icon_size;
            self.icon_size = icon_size;
            if reload {
                let loaded = match config::load(&self.path) {
                    Ok(loaded) => Some(loaded),
                    Err(error) => {
                        eprintln!("{} could not be read: {error}", self.path.display());
                        // A mistake while editing keeps the dock as it was, but on the first read
                        // the dock must still show up.
                        config.is_none().then(Config::default)
                    }
                };
                // Even an unchanged file is read again: saving it is how the user retries an app
                // that was not installed yet, or picks up the new icon of one that was updated.
                if let Some(loaded) = loaded {
                    config = Some(loaded);
                    changed = true;
                }
                // Only now: the folder exists once the file has been read or written.
                if !watching {
                    self.watch_file();
                    watching = true;
                }
            }

            if changed && let Some(config) = &config {
                let dir = self.path.parent().unwrap_or(Path::new(""));
                self.publish(resolve(&config.dock.apps, dir, self.icon_size));
            }
        }
        Ok(())
    }

    /// Sends `apps` to the page, unless it already has exactly these.
    fn publish(&self, apps: Vec<DockApp>) {
        let mut current = self.current.lock().unwrap_or_else(PoisonError::into_inner);
        if current.as_ref() == Some(&apps) {
            return;
        }
        *current = Some(apps.clone());
        drop(current);
        (self.on_change)(apps);
    }

    fn watch_file(&self) {
        let Some(dir) = self.path.parent() else {
            return;
        };
        let sender = self.sender.clone();
        let watched = config::watch(dir, move || {
            let _ = sender.send(Message::Reload);
        });
        if let Err(error) = watched {
            eprintln!("the settings file cannot be watched: {error}");
        }
    }
}

/// Apps the shell cannot find are left out, so the rest of the dock still works. `dir` is where
/// the settings are, which relative icon paths start from.
fn resolve(pinned: &[PinnedApp], dir: &Path, icon_size: u32) -> Vec<DockApp> {
    pinned
        .iter()
        .filter_map(|pinned| {
            let app = App::find(&pinned.app)
                .inspect_err(|error| eprintln!("{} is not an app: {error}", pinned.app))
                .ok()?;
            let name = pinned
                .name
                .clone()
                .or_else(|| app.name().ok())
                .unwrap_or_else(|| pinned.app.clone());
            let chosen = pinned.icon.as_ref().and_then(|icon| {
                let path = icon_path(icon, dir);
                shell::picture(&path, icon_size)
                    .inspect_err(|error| eprintln!("{} is not an icon: {error}", path.display()))
                    .ok()
            });
            let icon = chosen.or_else(|| {
                app.icon(icon_size)
                    .inspect_err(|error| eprintln!("{name} has no icon: {error}"))
                    .ok()
            });
            Some(DockApp {
                id: pinned.app.clone(),
                name,
                icon,
            })
        })
        .collect()
}

/// `icon` with its environment variables expanded and, if relative, under `dir`. Made absolute
/// too, which turns `/` into `\` and resolves `..`: the shell takes neither.
fn icon_path(icon: &str, dir: &Path) -> PathBuf {
    let path = dir.join(shell::expand_environment(icon));
    std::path::absolute(&path).unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_icons_are_next_to_the_settings() {
        let dir = Path::new(r"C:\Users\me\AppData\Roaming\com.piinduu.pane");

        assert_eq!(
            icon_path("icons/../icons/spotify.png", dir),
            dir.join(r"icons\spotify.png")
        );
    }

    #[test]
    fn absolute_icons_stay_where_they_are() {
        let dir = Path::new(r"C:\Users\me\AppData\Roaming\com.piinduu.pane");

        assert_eq!(
            icon_path(r"D:\Pictures\spotify.png", dir),
            Path::new(r"D:\Pictures\spotify.png")
        );
    }

    #[test]
    fn icons_can_use_environment_variables() {
        let dir = Path::new(r"C:\pane");
        let windows = std::env::var("SystemRoot").unwrap();

        assert_eq!(
            icon_path(r"%SystemRoot%\notepad.exe", dir),
            Path::new(&windows).join("notepad.exe")
        );
    }
}

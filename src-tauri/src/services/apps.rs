//! The apps in the dock: the pinned ones from the settings file and the running ones, kept up to
//! date with the file, the app windows and the dock's scale.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use serde::Serialize;
use ts_rs::TS;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

use super::app_windows::{self, AppIdentity, AppWindow};
use super::com::Com;
use super::config::{self, Config, PinnedApp};
use super::shell::{self, App};

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct DockApp {
    /// What launches the app: for a pinned app, what the settings file calls it; for any other,
    /// its AppID or the path of its program.
    pub id: String,
    pub name: String,
    /// PNG data URL, as many pixels square as the dock's icons take on screen. Null if the shell
    /// has none for the app.
    pub icon: Option<String>,
    pub pinned: bool,
    /// Whether the app has at least one app window.
    pub running: bool,
}

enum Message {
    Reload,
    IconSize(u32),
    Windows(Vec<AppWindow>),
}

/// What the dock shows, and how to tell which of its apps a window belongs to.
#[derive(Default)]
struct DockState {
    apps: Option<Vec<DockApp>>,
    owners: Owners,
}

#[derive(Clone, Default)]
struct Owners {
    /// The id and identity of every pinned app, in dock order.
    pinned: Vec<(String, AppIdentity)>,
    /// The id of every running app that is not pinned, by its key.
    unpinned: HashMap<String, String>,
}

impl Owners {
    /// Whether `window` belongs to the dock app `id`. An app pinned twice, even under two ids,
    /// owns its windows in both places.
    fn owns(&self, id: &str, window: &AppIdentity) -> bool {
        let pinned: Vec<&AppIdentity> = self.pinned.iter().map(|(_, identity)| identity).collect();
        match owner_of(&pinned, window) {
            Some(Owner::Pinned(indices)) => indices.iter().any(|&i| self.pinned[i].0 == id),
            Some(Owner::Unpinned(key)) => self.unpinned.get(&key).is_some_and(|app| app == id),
            None => false,
        }
    }
}

/// Who a window belongs to in the dock.
#[derive(Debug, PartialEq)]
enum Owner {
    /// The pinned apps it belongs to: an app pinned twice owns its windows twice.
    Pinned(Vec<usize>),
    /// A running app that is not pinned, by its key.
    Unpinned(String),
}

/// A pinned app comes first, as in the dock; `None` for a window with nothing to tell its app by.
fn owner_of(pinned: &[&AppIdentity], window: &AppIdentity) -> Option<Owner> {
    let indices: Vec<usize> = (0..pinned.len())
        .filter(|&index| pinned[index].is_same_app(window))
        .collect();
    if !indices.is_empty() {
        return Some(Owner::Pinned(indices));
    }
    window
        .app_id
        .as_ref()
        .or(window.program.as_ref())
        .map(|key| Owner::Unpinned(key.to_lowercase()))
}

/// What a click on a dock app does.
#[derive(Debug, PartialEq)]
enum Click {
    Launch,
    Show(isize),
    Minimize(isize),
}

/// `windows` are the app's, topmost first; `front` is the window in front and its owners.
fn click(windows: &[isize], front: &[isize]) -> Click {
    let in_front = front.iter().find(|window| windows.contains(window));
    match (windows, in_front) {
        ([], _) => Click::Launch,
        ([last_used, ..], None) => Click::Show(*last_used),
        ([only], Some(_)) => Click::Minimize(*only),
        // Going to its bottom window each time goes through all of them. The one in front need not
        // be its topmost: an always-on-top window of the app stays above it.
        (_, Some(current)) => {
            let next = windows.iter().rev().find(|window| *window != current);
            Click::Show(*next.unwrap_or(current))
        }
    }
}

/// Follows the settings file and the app windows for the rest of the app's life.
pub struct AppsWatch {
    sender: Sender<Message>,
    shared: Arc<Mutex<DockState>>,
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
        let shared = Arc::new(Mutex::new(DockState::default()));
        let watch = Watch {
            path,
            icon_size,
            sender: sender.clone(),
            receiver,
            shared: Arc::clone(&shared),
            on_change: Box::new(on_change),
            pinned: Vec::new(),
            windows: Vec::new(),
            order: Vec::new(),
            unpinned: HashMap::new(),
        };
        let _ = sender.send(Message::Reload);
        thread::Builder::new().name("apps".into()).spawn(move || {
            if let Err(error) = watch.run() {
                eprintln!("the pinned apps cannot be read: {error}");
            }
        })?;

        // Without it the dock still shows and launches the pinned apps.
        let windows = sender.clone();
        let watched = app_windows::watch(move |list| {
            let _ = windows.send(Message::Windows(list));
        });
        if let Err(error) = watched {
            eprintln!("the app windows watch could not start: {error}");
        }
        Ok(Self { sender, shared })
    }

    /// `None` until the apps have been read for the first time.
    pub fn current(&self) -> Option<Vec<DockApp>> {
        self.lock().apps.clone()
    }

    /// Reads the icons again at `size` pixels, if that is a new size.
    pub fn set_icon_size(&self, size: u32) {
        let _ = self.sender.send(Message::IconSize(size));
    }

    /// Launches an app in the dock on a thread of its own, so a slow start or an error dialog
    /// from the shell holds nothing up. Returns `false` if the dock has no app with that id.
    pub fn launch(&self, id: &str) -> bool {
        if !self.has(id) {
            return false;
        }
        let app = id.to_owned();
        spawn_for_click("launch", id, move || launch(&app));
        true
    }

    /// Does what a click on the app does: launches it, brings it to the front, minimizes it or
    /// goes to its next window. Returns `false` if the dock has no app with that id.
    pub fn activate(&self, id: &str) -> bool {
        if !self.has(id) {
            return false;
        }
        let owners = self.lock().owners.clone();
        let app = id.to_owned();
        spawn_for_click("activate", id, move || {
            let windows: Vec<isize> = app_windows::list()
                .into_iter()
                .filter(|window| owners.owns(&app, &window.app))
                .map(|window| window.handle)
                .collect();
            match click(&windows, &app_windows::foreground_and_owners()) {
                Click::Launch => launch(&app),
                Click::Show(window) => app_windows::bring_to_front(window),
                Click::Minimize(window) => app_windows::minimize(window),
            }
        });
        true
    }

    fn has(&self, id: &str) -> bool {
        self.lock()
            .apps
            .as_ref()
            .is_some_and(|apps| apps.iter().any(|app| app.id == id))
    }

    fn lock(&self) -> MutexGuard<'_, DockState> {
        self.shared.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Runs `work` for a click on the dock on a thread of its own with COM, so a slow start, an
/// error dialog from the shell or a window that stopped responding holds nothing up.
fn spawn_for_click(name: &str, id: &str, work: impl FnOnce() + Send + 'static) {
    let spawned =
        thread::Builder::new()
            .name(name.into())
            .spawn(move || match Com::init_single_threaded() {
                Ok(_com) => work(),
                Err(error) => eprintln!("the shell cannot be used: {error}"),
            });
    if let Err(error) = spawned {
        eprintln!("the click on {id} was lost: {error}");
    }
}

fn launch(app: &str) {
    // Pane is never the foreground app (its windows take no focus), but the click that got here
    // was the last input, which gives the whole process the right to put a window in front, and
    // to pass it on to an app it starts. Without this a new window can open behind the others.
    // Only here: any process may take the front until the next input.
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    if let Err(error) = App::find(app).and_then(|app| app.launch()) {
        eprintln!("{app} could not be launched: {error}");
    }
}

/// A pinned app that the shell found.
struct Pinned {
    app: DockApp,
    identity: AppIdentity,
}

struct Watch {
    path: PathBuf,
    icon_size: u32,
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    shared: Arc<Mutex<DockState>>,
    on_change: Box<dyn Fn(Vec<DockApp>) + Send>,
    pinned: Vec<Pinned>,
    windows: Vec<AppIdentity>,
    /// Keys of the running apps that are not pinned, in the order they opened.
    order: Vec<String>,
    /// Running apps that are not pinned, by key, so that their icons are read once. `None` for
    /// one the shell could not find.
    unpinned: HashMap<String, Option<DockApp>>,
}

impl Watch {
    fn run(mut self) -> windows::core::Result<()> {
        let _com = Com::init().inspect_err(|_| {
            // The page waits for a first list before it lays the dock out at all.
            self.publish(Vec::new(), Owners::default());
        })?;
        let mut config: Option<Config> = None;
        let mut watching = false;

        while let Ok(first) = self.receiver.recv() {
            let mut reload = false;
            let mut icon_size = self.icon_size;
            let mut windows = None;
            // A burst of messages (a save and a scale change) is read as one.
            for message in std::iter::once(first).chain(self.receiver.try_iter()) {
                match message {
                    Message::Reload => reload = true,
                    Message::IconSize(size) => icon_size = size,
                    Message::Windows(list) => windows = Some(list),
                }
            }

            let resized = icon_size != self.icon_size;
            self.icon_size = icon_size;
            if resized {
                self.unpinned.clear();
            }
            let mut repin = resized;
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
                    repin = true;
                }
                // Only now: the folder exists once the file has been read or written.
                if !watching {
                    self.watch_file();
                    watching = true;
                }
            }
            if repin && let Some(config) = &config {
                let dir = self.path.parent().unwrap_or(Path::new(""));
                self.pinned = resolve(&config.dock.apps, dir, self.icon_size);
            }
            if let Some(windows) = windows {
                self.windows = windows.into_iter().map(|window| window.app).collect();
            }

            // Until the settings have been read there is no dock to show.
            if config.is_some() {
                let (apps, owners) = self.compose();
                self.publish(apps, owners);
            }
        }
        Ok(())
    }

    /// The dock as it is now: the pinned apps, then the other running apps.
    fn compose(&mut self) -> (Vec<DockApp>, Owners) {
        let identities: Vec<&AppIdentity> =
            self.pinned.iter().map(|pinned| &pinned.identity).collect();
        let (running, others) = group_windows(&identities, &self.windows);
        let keys: Vec<String> = others.iter().map(|(key, _)| key.clone()).collect();
        self.order = keep_order(&self.order, &keys);
        self.unpinned.retain(|key, _| keys.contains(key));

        let mut apps: Vec<DockApp> = self
            .pinned
            .iter()
            .zip(running)
            .map(|(pinned, running)| DockApp {
                running,
                ..pinned.app.clone()
            })
            .collect();
        let mut owners = Owners {
            pinned: self
                .pinned
                .iter()
                .map(|pinned| (pinned.app.id.clone(), pinned.identity.clone()))
                .collect(),
            unpinned: HashMap::new(),
        };
        for key in &self.order {
            let Some((_, window)) = others.iter().find(|(other, _)| other == key) else {
                continue;
            };
            let icon_size = self.icon_size;
            let found = self
                .unpinned
                .entry(key.clone())
                .or_insert_with(|| find_unpinned(window, icon_size));
            let Some(found) = found else {
                continue;
            };
            // Two keys can come down to one app: a window whose AppID the shell does not know falls
            // back to its program, which is also the key of the program's windows without one.
            if !apps.iter().any(|app| !app.pinned && app.id == found.id) {
                apps.push(found.clone());
            }
            owners.unpinned.insert(key.clone(), found.id.clone());
        }
        (apps, owners)
    }

    /// Sends `apps` to the page, unless it already has exactly these.
    fn publish(&self, apps: Vec<DockApp>, owners: Owners) {
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        shared.owners = owners;
        if shared.apps.as_ref() == Some(&apps) {
            return;
        }
        shared.apps = Some(apps.clone());
        drop(shared);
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

/// Which pinned apps have windows, and every other app with windows once, keyed, in the order
/// its first window comes.
fn group_windows<'a>(
    pinned: &[&AppIdentity],
    windows: &'a [AppIdentity],
) -> (Vec<bool>, Vec<(String, &'a AppIdentity)>) {
    let mut running = vec![false; pinned.len()];
    let mut others: Vec<(String, &AppIdentity)> = Vec::new();
    for window in windows {
        match owner_of(pinned, window) {
            Some(Owner::Pinned(indices)) => indices.into_iter().for_each(|i| running[i] = true),
            Some(Owner::Unpinned(key)) if !others.iter().any(|(other, _)| *other == key) => {
                others.push((key, window));
            }
            _ => {}
        }
    }
    (running, others)
}

/// The apps that were already there keep their place, and new ones go at the end.
fn keep_order(previous: &[String], now: &[String]) -> Vec<String> {
    previous
        .iter()
        .filter(|key| now.contains(key))
        .chain(now.iter().filter(|key| !previous.contains(key)))
        .cloned()
        .collect()
}

/// By its AppID if the Start menu knows it, so it launches as from there; otherwise by its
/// program, named as the program describes itself.
fn find_unpinned(window: &AppIdentity, icon_size: u32) -> Option<DockApp> {
    let unpinned_app = |id: &str, name: String, app: &App| DockApp {
        id: id.to_owned(),
        name,
        icon: app.icon(icon_size).ok(),
        pinned: false,
        running: true,
    };
    if let Some(id) = &window.app_id
        && let Ok(app) = App::find(id)
    {
        let name = app.name().unwrap_or_else(|_| id.clone());
        return Some(unpinned_app(id, name, &app));
    }
    let program = window.program.as_ref()?;
    let app = App::find(program)
        .inspect_err(|error| eprintln!("{program} is not an app: {error}"))
        .ok()?;
    let name = app
        .description()
        .or_else(|| app.name().ok())
        .unwrap_or_else(|| program.clone());
    Some(unpinned_app(program, name, &app))
}

/// Apps the shell cannot find are left out, so the rest of the dock still works. `dir` is where
/// the settings are, which relative icon paths start from.
fn resolve(pinned: &[PinnedApp], dir: &Path, icon_size: u32) -> Vec<Pinned> {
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
            Some(Pinned {
                app: DockApp {
                    id: pinned.app.clone(),
                    name,
                    icon,
                    pinned: true,
                    running: false,
                },
                identity: AppIdentity {
                    app_id: app.app_id(),
                    program: app.program(),
                },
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

    const SPOTIFY: &str = r"C:\Users\me\AppData\Roaming\Spotify\Spotify.exe";
    const CODE: &str = r"C:\Users\me\AppData\Local\Programs\Microsoft VS Code\Code.exe";
    const TERMINAL: &str = "Microsoft.WindowsTerminal_8wekyb3d8bbwe!App";

    fn identity(app_id: Option<&str>, program: Option<&str>) -> AppIdentity {
        AppIdentity {
            app_id: app_id.map(str::to_owned),
            program: program.map(str::to_owned),
        }
    }

    fn keys(keys: &[&str]) -> Vec<String> {
        keys.iter().map(|key| (*key).to_owned()).collect()
    }

    #[test]
    fn pinned_apps_with_windows_are_running() {
        let chrome = identity(Some("Chrome"), None);
        let spotify = identity(None, Some(SPOTIFY));
        let windows = [identity(Some("Chrome"), None)];

        let (running, others) = group_windows(&[&chrome, &spotify], &windows);

        assert_eq!(running, [true, false]);
        assert!(others.is_empty());
    }

    #[test]
    fn an_app_pinned_twice_runs_in_both_places() {
        let spotify = identity(None, Some(SPOTIFY));

        let (running, _) = group_windows(&[&spotify, &spotify], std::slice::from_ref(&spotify));

        assert_eq!(running, [true, true]);
    }

    #[test]
    fn unpinned_apps_come_once_each_in_window_order() {
        let spotify = identity(None, Some(SPOTIFY));
        let windows = [
            identity(None, Some(CODE)),
            identity(Some(TERMINAL), None),
            identity(None, Some(CODE)),
        ];

        let (_, others) = group_windows(&[&spotify], &windows);

        let keys: Vec<&str> = others.iter().map(|(key, _)| key.as_str()).collect();
        assert_eq!(keys, [CODE.to_lowercase(), TERMINAL.to_lowercase()]);
    }

    #[test]
    fn windows_with_nothing_to_go_by_belong_to_no_app() {
        assert_eq!(owner_of(&[], &identity(None, None)), None);
    }

    #[test]
    fn unpinned_apps_keep_their_place() {
        let order = keep_order(&keys(&["code", "steam"]), &keys(&["steam", "code"]));

        assert_eq!(order, keys(&["code", "steam"]));
    }

    #[test]
    fn new_unpinned_apps_go_last() {
        let order = keep_order(&keys(&["code"]), &keys(&["notepad", "code"]));

        assert_eq!(order, keys(&["code", "notepad"]));
    }

    #[test]
    fn closed_apps_leave_the_order() {
        let order = keep_order(
            &keys(&["code", "steam", "notepad"]),
            &keys(&["notepad", "code"]),
        );

        assert_eq!(order, keys(&["code", "notepad"]));
    }

    #[test]
    fn windows_belong_to_a_pinned_app_before_any_other() {
        let owners = Owners {
            pinned: vec![("Spotify".into(), identity(None, Some(SPOTIFY)))],
            unpinned: HashMap::from([
                (CODE.to_lowercase(), CODE.to_owned()),
                (SPOTIFY.to_lowercase(), SPOTIFY.to_owned()),
            ]),
        };
        let spotify = identity(None, Some(SPOTIFY));

        assert!(owners.owns("Spotify", &spotify));
        assert!(!owners.owns(SPOTIFY, &spotify));
        assert!(owners.owns(CODE, &identity(None, Some(CODE))));
        assert!(!owners.owns(CODE, &identity(None, Some(r"C:\other.exe"))));
    }

    #[test]
    fn an_app_pinned_twice_under_two_ids_owns_its_windows_in_both_places() {
        let owners = Owners {
            pinned: vec![
                (
                    "Spotify".into(),
                    identity(Some("Spotify.App"), Some(SPOTIFY)),
                ),
                (SPOTIFY.into(), identity(None, Some(SPOTIFY))),
            ],
            unpinned: HashMap::new(),
        };
        let window = identity(None, Some(SPOTIFY));

        assert!(owners.owns("Spotify", &window));
        assert!(owners.owns(SPOTIFY, &window));
    }

    #[test]
    fn an_app_without_windows_is_launched() {
        assert_eq!(click(&[], &[7]), Click::Launch);
    }

    #[test]
    fn an_app_behind_comes_to_the_front_with_its_last_used_window() {
        assert_eq!(click(&[1, 2, 3], &[9]), Click::Show(1));
        assert_eq!(click(&[1], &[9]), Click::Show(1));
    }

    #[test]
    fn an_app_in_front_with_one_window_is_minimized() {
        assert_eq!(click(&[1], &[1]), Click::Minimize(1));
    }

    #[test]
    fn an_app_in_front_with_several_windows_goes_to_the_next() {
        assert_eq!(click(&[1, 2, 3], &[1]), Click::Show(3));
    }

    #[test]
    fn an_app_is_in_front_when_a_window_it_owns_is() {
        // A dialog (8) owned by the app's window 2, which an owner of its own (5) does not hide.
        assert_eq!(click(&[2], &[8, 2, 5]), Click::Minimize(2));
    }

    #[test]
    fn going_to_the_next_window_skips_the_one_in_front() {
        // Window 1 stays on top of the others, so the one in front is not the app's topmost.
        assert_eq!(click(&[1, 2], &[2]), Click::Show(1));
    }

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

//! What is playing, as apps publish it to the media controls that Windows shows over the volume
//! flyout (System Media Transport Controls). Spotify, browsers and most players report there.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as RepeatMode;
use windows::Storage::Streams::{IRandomAccessStream, IRandomAccessStreamReference};
use windows::Win32::Foundation::ERROR_TIMEOUT;
use windows::core::{Error, Interface, Result, RuntimeType};
use windows_future::{AsyncOperationCompletedHandler, IAsyncOperation};

use super::artwork::{self, Artwork};
use super::wallpaper::Com;

/// Apps report one change as a burst of events: Spotify sends the title and the cover apart.
const SETTLE: Duration = Duration::from_millis(150);
/// Longest wait for a read that an app answers. One that hangs must not stop the watch.
const READ_TIMEOUT: Duration = Duration::from_secs(2);
/// Windows counts time in 100 ns ticks, and dates from 1601-01-01.
const TICKS_PER_MS: f64 = 10_000.0;
const UNIX_EPOCH_TICKS: i64 = 116_444_736_000_000_000;

#[derive(Clone, Debug, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub controls: Controls,
    /// Null when the app does not say.
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    /// Null for streams without a length.
    pub timeline: Option<Timeline>,
    pub artwork: Option<Artwork>,
}

/// What the app lets others do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Controls {
    pub play_pause: bool,
    pub previous: bool,
    pub next: bool,
    pub seek: bool,
    pub shuffle: bool,
    pub repeat: bool,
}

/// Where playback was at a given moment. The page moves it forward on its own while it plays.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct Timeline {
    /// Milliseconds into the track at `at`.
    pub position: f64,
    /// Length of the track in milliseconds.
    pub duration: f64,
    /// Unix time in milliseconds.
    pub at: f64,
    /// Playback speed, 1 at normal speed.
    pub rate: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum Repeat {
    Off,
    Track,
    List,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize, TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export)]
pub enum MediaAction {
    PlayPause,
    Previous,
    Next,
    /// Jumps to `position` milliseconds into the track.
    Seek {
        position: f64,
    },
    Shuffle {
        on: bool,
    },
    Repeat {
        mode: Repeat,
    },
}

/// Follows the session that Windows picks as current, for the rest of the app's life.
pub struct MediaWatch {
    sender: Sender<Message>,
    current: Arc<Mutex<Option<NowPlaying>>>,
}

impl MediaWatch {
    /// `on_change` runs on the watch's own thread.
    pub fn start(on_change: impl Fn(Option<NowPlaying>) + Send + 'static) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let current = Arc::new(Mutex::new(None));
        let watch = Watch {
            sender: sender.clone(),
            receiver,
            current: Arc::clone(&current),
            on_change: Box::new(on_change),
        };
        thread::Builder::new().name("media".into()).spawn(move || {
            if let Err(error) = watch.run() {
                eprintln!("media sessions cannot be followed: {error}");
            }
        })?;
        Ok(Self { sender, current })
    }

    pub fn current(&self) -> Option<NowPlaying> {
        self.current.lock().ok()?.clone()
    }

    /// Asks the app to act. If it does, it reports the result with its usual change events.
    pub fn run(&self, action: MediaAction) {
        let _ = self.sender.send(Message::Action(action));
    }
}

#[derive(Clone, Copy, Debug)]
enum Message {
    Session,
    Track,
    Playback,
    Timeline,
    Action(MediaAction),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Changes {
    session: bool,
    track: bool,
    playback: bool,
    timeline: bool,
}

impl Changes {
    fn add(&mut self, message: Message) {
        match message {
            Message::Session => self.session = true,
            Message::Track => self.track = true,
            Message::Playback => self.playback = true,
            Message::Timeline => self.timeline = true,
            Message::Action(_) => {}
        }
    }

    fn all() -> Self {
        Self {
            session: true,
            track: true,
            playback: true,
            timeline: true,
        }
    }
}

struct Watch {
    // Cloned into the event handlers, which only send a message: they run on Windows threads,
    // and the session is only read here.
    sender: Sender<Message>,
    receiver: Receiver<Message>,
    current: Arc<Mutex<Option<NowPlaying>>>,
    on_change: Box<dyn Fn(Option<NowPlaying>) + Send>,
}

impl Watch {
    fn run(self) -> Result<()> {
        let _com = Com::init()?;
        let manager = finish(Manager::RequestAsync()?)?;
        // Both live as long as the thread, which is the whole app.
        manager.CurrentSessionChanged(&handler(&self.sender, Message::Session))?;
        manager.SessionsChanged(&handler(&self.sender, Message::Session))?;

        let mut followed: Option<Followed> = None;
        let mut state = State::default();
        let mut changes = Changes::all();
        loop {
            if changes.session {
                // The old session's handlers go first, so it cannot report into the new state.
                drop(followed.take());
                followed = manager.GetCurrentSession().ok().and_then(|session| {
                    Followed::new(session, &self.sender)
                        .inspect_err(|error| {
                            eprintln!("a media session cannot be followed: {error}")
                        })
                        .ok()
                });
                state = State::default();
                changes = Changes::all();
            }
            if let Some(followed) = &followed {
                state.update(&followed.session, changes, now());
            }
            self.publish(state.now_playing());

            let Some(next) = self.wait(followed.as_ref().map(|f| &f.session), &state) else {
                return Ok(());
            };
            changes = next;
        }
    }

    /// Blocks until something changes and the burst it came in is over. Actions asked for
    /// meanwhile run straight away. `None` once the channel is closed.
    fn wait(&self, session: Option<&Session>, state: &State) -> Option<Changes> {
        let mut changes = Changes::default();
        let mut deadline: Option<Instant> = None;
        loop {
            let message = match deadline {
                None => self.receiver.recv().ok()?,
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    match self.receiver.recv_timeout(left) {
                        Ok(message) => message,
                        Err(RecvTimeoutError::Timeout) => return Some(changes),
                        Err(RecvTimeoutError::Disconnected) => return None,
                    }
                }
            };
            match message {
                Message::Action(action) => {
                    if let Some(session) = session {
                        act(session, state, action);
                    }
                }
                change => {
                    changes.add(change);
                    deadline.get_or_insert_with(|| Instant::now() + SETTLE);
                }
            }
        }
    }

    fn publish(&self, now_playing: Option<NowPlaying>) {
        let Ok(mut current) = self.current.lock() else {
            return;
        };
        if *current == now_playing {
            return;
        }
        current.clone_from(&now_playing);
        drop(current);
        (self.on_change)(now_playing);
    }
}

/// The current session with our handlers on it, which are removed when it is dropped.
struct Followed {
    session: Session,
    track: Option<i64>,
    playback: Option<i64>,
    timeline: Option<i64>,
}

impl Followed {
    fn new(session: Session, sender: &Sender<Message>) -> Result<Self> {
        let mut followed = Self {
            session,
            track: None,
            playback: None,
            timeline: None,
        };
        // Each token is stored as soon as it exists, so a later failure still removes it.
        followed.track = Some(
            followed
                .session
                .MediaPropertiesChanged(&handler(sender, Message::Track))?,
        );
        followed.playback = Some(
            followed
                .session
                .PlaybackInfoChanged(&handler(sender, Message::Playback))?,
        );
        followed.timeline = Some(
            followed
                .session
                .TimelinePropertiesChanged(&handler(sender, Message::Timeline))?,
        );
        Ok(followed)
    }
}

impl Drop for Followed {
    fn drop(&mut self) {
        if let Some(token) = self.track {
            let _ = self.session.RemoveMediaPropertiesChanged(token);
        }
        if let Some(token) = self.playback {
            let _ = self.session.RemovePlaybackInfoChanged(token);
        }
        if let Some(token) = self.timeline {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

fn handler<S, A>(sender: &Sender<Message>, message: Message) -> TypedEventHandler<S, A>
where
    S: RuntimeType + 'static,
    A: RuntimeType + 'static,
{
    let sender = sender.clone();
    TypedEventHandler::new(move |_, _| {
        let _ = sender.send(message);
        Ok(())
    })
}

/// What the current session last reported. Each part is read again only when it changes.
#[derive(Default)]
struct State {
    track: Option<Track>,
    artwork: Option<Artwork>,
    playback: Playback,
    progress: Option<Progress>,
    /// Where the app's timeline starts, which a seek counts from.
    start: i64,
}

#[derive(Clone, Debug, PartialEq)]
struct Track {
    title: String,
    artist: String,
    album: String,
}

#[derive(Clone, Copy, Debug)]
struct Playback {
    playing: bool,
    controls: Controls,
    /// Whether the app takes a single play/pause toggle, or only play and pause apart.
    toggle: bool,
    shuffle: Option<bool>,
    repeat: Option<Repeat>,
    rate: f64,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            playing: false,
            controls: Controls::default(),
            toggle: false,
            shuffle: None,
            repeat: None,
            rate: 1.0,
        }
    }
}

impl State {
    fn update(&mut self, session: &Session, changes: Changes, now: f64) {
        if changes.track {
            match read_track(session) {
                Ok((track, artwork)) => (self.track, self.artwork) = (track, artwork),
                Err(error) => eprintln!("the track could not be read: {error}"),
            }
        }
        if changes.playback {
            match read_playback(session) {
                Ok(playback) => {
                    // Until now it played, or not, as the app said last time.
                    let (playing, rate) = (self.playback.playing, self.playback.rate);
                    self.progress = self.progress.map(|p| p.carried(now, playing, rate));
                    self.playback = playback;
                }
                Err(error) => eprintln!("the playback state could not be read: {error}"),
            }
        }
        if changes.timeline {
            match read_timeline(session, &self.playback, now) {
                Ok((progress, start)) => (self.progress, self.start) = (progress, start),
                Err(error) => eprintln!("the timeline could not be read: {error}"),
            }
        }
    }

    fn now_playing(&self) -> Option<NowPlaying> {
        let track = self.track.clone()?;
        let playback = self.playback;
        Some(NowPlaying {
            title: track.title,
            artist: track.artist,
            album: track.album,
            playing: playback.playing,
            controls: playback.controls,
            shuffle: playback.shuffle,
            repeat: playback.repeat,
            timeline: self.progress.map(|progress| Timeline {
                position: progress.position,
                duration: progress.duration,
                at: progress.at,
                rate: playback.rate,
            }),
            artwork: self.artwork.clone(),
        })
    }
}

/// Where the track was at `at`, all in milliseconds. Apps only report it now and then (Spotify on
/// each track, seek and pause), so it is carried from one report to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Progress {
    position: f64,
    duration: f64,
    at: f64,
}

impl Progress {
    /// From a report the app made at `updated`. A report older than the whole track comes from a
    /// clock that cannot be trusted (some apps leave it at zero) and is taken as current.
    fn reported(
        position: f64,
        duration: f64,
        updated: f64,
        playing: bool,
        rate: f64,
        now: f64,
    ) -> Option<Self> {
        if duration.is_nan() || duration <= 0.0 {
            return None;
        }
        let mut elapsed = if playing {
            (now - updated).max(0.0) * rate
        } else {
            0.0
        };
        if elapsed > duration {
            elapsed = 0.0;
        }
        Some(Self {
            position: (position + elapsed).clamp(0.0, duration),
            duration,
            at: now,
        })
    }

    /// Moved on to `now`, having played until then if `playing`.
    fn carried(self, now: f64, playing: bool, rate: f64) -> Self {
        let elapsed = if playing {
            (now - self.at).max(0.0) * rate
        } else {
            0.0
        };
        Self {
            position: (self.position + elapsed).min(self.duration),
            at: now,
            ..self
        }
    }
}

fn read_track(session: &Session) -> Result<(Option<Track>, Option<Artwork>)> {
    let properties = finish(session.TryGetMediaPropertiesAsync()?)?;
    let title = properties.Title()?.to_string_lossy();
    if title.trim().is_empty() {
        return Ok((None, None));
    }
    let mut artist = properties.Artist()?.to_string_lossy();
    if artist.is_empty() {
        artist = properties.AlbumArtist()?.to_string_lossy();
    }
    let track = Track {
        title,
        artist,
        album: properties.AlbumTitle()?.to_string_lossy(),
    };
    // A track without a cover, or with one that cannot be read, is still shown.
    let artwork = properties.Thumbnail().ok().and_then(|thumbnail| {
        read_artwork(&thumbnail)
            .inspect_err(|error| eprintln!("the cover could not be read: {error}"))
            .ok()
    });
    Ok((Some(track), artwork))
}

fn read_artwork(thumbnail: &IRandomAccessStreamReference) -> Result<Artwork> {
    let stream: IRandomAccessStream = finish(thumbnail.OpenReadAsync()?)?.cast()?;
    artwork::read(&stream)
}

fn read_playback(session: &Session) -> Result<Playback> {
    let info = session.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let toggle = controls.IsPlayPauseToggleEnabled()?;
    Ok(Playback {
        playing: info.PlaybackStatus()? == Status::Playing,
        controls: Controls {
            play_pause: toggle || controls.IsPlayEnabled()? || controls.IsPauseEnabled()?,
            previous: controls.IsPreviousEnabled()?,
            next: controls.IsNextEnabled()?,
            seek: controls.IsPlaybackPositionEnabled()?,
            shuffle: controls.IsShuffleEnabled()?,
            repeat: controls.IsRepeatEnabled()?,
        },
        toggle,
        // A null value is an app that does not say.
        shuffle: info.IsShuffleActive().and_then(|value| value.Value()).ok(),
        repeat: info
            .AutoRepeatMode()
            .and_then(|value| value.Value())
            .ok()
            .map(Repeat::from),
        rate: info
            .PlaybackRate()
            .and_then(|value| value.Value())
            .ok()
            .filter(|rate| *rate > 0.0)
            .unwrap_or(1.0),
    })
}

fn read_timeline(
    session: &Session,
    playback: &Playback,
    now: f64,
) -> Result<(Option<Progress>, i64)> {
    let timeline = session.GetTimelineProperties()?;
    let start = timeline.StartTime()?.Duration;
    let end = timeline.EndTime()?.Duration;
    let position = timeline.Position()?.Duration;
    let updated = unix_ms(timeline.LastUpdatedTime()?.UniversalTime);
    let progress = Progress::reported(
        ms(position - start),
        ms(end - start),
        updated,
        playback.playing,
        playback.rate,
        now,
    );
    Ok((progress, start))
}

/// Not waited for, so an app that hangs cannot stop the watch.
fn act(session: &Session, state: &State, action: MediaAction) {
    let sent = match action {
        MediaAction::PlayPause if state.playback.toggle => session.TryTogglePlayPauseAsync(),
        MediaAction::PlayPause if state.playback.playing => session.TryPauseAsync(),
        MediaAction::PlayPause => session.TryPlayAsync(),
        MediaAction::Previous => session.TrySkipPreviousAsync(),
        MediaAction::Next => session.TrySkipNextAsync(),
        MediaAction::Seek { position } => {
            session.TryChangePlaybackPositionAsync(state.start + (position * TICKS_PER_MS) as i64)
        }
        MediaAction::Shuffle { on } => session.TryChangeShuffleActiveAsync(on),
        MediaAction::Repeat { mode } => session.TryChangeAutoRepeatModeAsync(mode.into()),
    };
    if let Err(error) = sent {
        eprintln!("the media session refused {action:?}: {error}");
    }
}

impl From<RepeatMode> for Repeat {
    fn from(mode: RepeatMode) -> Self {
        match mode {
            RepeatMode::Track => Self::Track,
            RepeatMode::List => Self::List,
            _ => Self::Off,
        }
    }
}

impl From<Repeat> for RepeatMode {
    fn from(repeat: Repeat) -> Self {
        match repeat {
            Repeat::Off => Self::None,
            Repeat::Track => Self::Track,
            Repeat::List => Self::List,
        }
    }
}

/// The result of `operation`, or a timeout error after [`READ_TIMEOUT`].
fn finish<T: RuntimeType + 'static>(operation: IAsyncOperation<T>) -> Result<T> {
    let (done, finished) = mpsc::channel();
    // Windows calls it straight away if the operation has already completed.
    operation.SetCompleted(&AsyncOperationCompletedHandler::new(move |_, _| {
        let _ = done.send(());
        Ok(())
    }))?;
    if finished.recv_timeout(READ_TIMEOUT).is_err() {
        let _ = operation.Cancel();
        return Err(Error::from(ERROR_TIMEOUT.to_hresult()));
    }
    operation.GetResults()
}

fn ms(ticks: i64) -> f64 {
    ticks as f64 / TICKS_PER_MS
}

fn unix_ms(ticks: i64) -> f64 {
    ms(ticks - UNIX_EPOCH_TICKS)
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |elapsed| elapsed.as_secs_f64() * 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: f64 = 60_000.0;

    #[test]
    fn a_report_while_playing_counts_the_time_since() {
        let progress = Progress::reported(10_000.0, 3.0 * MINUTE, 1_000.0, true, 1.0, 4_000.0);

        assert_eq!(
            progress,
            Some(Progress {
                position: 13_000.0,
                duration: 3.0 * MINUTE,
                at: 4_000.0
            })
        );
    }

    #[test]
    fn a_report_while_paused_stays_where_it_was() {
        let progress = Progress::reported(10_000.0, 3.0 * MINUTE, 1_000.0, false, 1.0, 4_000.0);

        assert_eq!(progress.map(|p| p.position), Some(10_000.0));
    }

    #[test]
    fn playback_speed_counts() {
        let progress = Progress::reported(0.0, 3.0 * MINUTE, 0.0, true, 1.5, 2_000.0);

        assert_eq!(progress.map(|p| p.position), Some(3_000.0));
    }

    #[test]
    fn a_report_from_a_broken_clock_is_taken_as_current() {
        let now = 1_765_000_000_000.0;
        let progress = Progress::reported(30_000.0, 3.0 * MINUTE, 0.0, true, 1.0, now);

        assert_eq!(progress.map(|p| p.position), Some(30_000.0));
    }

    #[test]
    fn tracks_without_a_length_have_no_timeline() {
        assert_eq!(Progress::reported(0.0, 0.0, 0.0, true, 1.0, 0.0), None);
        assert_eq!(Progress::reported(0.0, f64::NAN, 0.0, true, 1.0, 0.0), None);
    }

    #[test]
    fn progress_never_passes_the_end() {
        let progress = Progress::reported(170_000.0, 3.0 * MINUTE, 0.0, true, 1.0, 20_000.0);

        assert_eq!(progress.map(|p| p.position), Some(3.0 * MINUTE));
    }

    #[test]
    fn pausing_keeps_the_time_played_until_then() {
        let progress = Progress {
            position: 10_000.0,
            duration: 3.0 * MINUTE,
            at: 0.0,
        };

        let paused = progress.carried(5_000.0, true, 1.0);
        let later = paused.carried(60_000.0, false, 1.0);

        assert_eq!(paused.position, 15_000.0);
        assert_eq!(later.position, 15_000.0);
        assert_eq!(later.at, 60_000.0);
    }

    #[test]
    fn bursts_of_events_add_up() {
        let mut changes = Changes::default();
        changes.add(Message::Track);
        changes.add(Message::Track);
        changes.add(Message::Timeline);
        changes.add(Message::Action(MediaAction::Next));

        assert_eq!(
            changes,
            Changes {
                track: true,
                timeline: true,
                ..Changes::default()
            }
        );
    }

    #[test]
    fn nothing_plays_without_a_track() {
        let state = State {
            playback: Playback {
                playing: true,
                ..Playback::default()
            },
            ..State::default()
        };

        assert_eq!(state.now_playing(), None);
    }

    #[test]
    fn now_playing_carries_the_playback_rate() {
        let state = State {
            track: Some(Track {
                title: "Song".into(),
                artist: "Artist".into(),
                album: "Album".into(),
            }),
            playback: Playback {
                playing: true,
                rate: 2.0,
                ..Playback::default()
            },
            progress: Some(Progress {
                position: 1.0,
                duration: 2.0,
                at: 3.0,
            }),
            ..State::default()
        };

        let timeline = state.now_playing().and_then(|n| n.timeline);

        assert_eq!(timeline.map(|t| t.rate), Some(2.0));
    }

    #[test]
    fn windows_dates_become_unix_time() {
        // 2020-01-01T00:00:00Z
        assert_eq!(unix_ms(132_223_104_000_000_000), 1_577_836_800_000.0);
    }

    #[test]
    fn actions_come_from_the_page_as_tagged_objects() {
        let seek: MediaAction =
            serde_json::from_str(r#"{ "kind": "seek", "position": 1500 }"#).unwrap();
        let repeat: MediaAction =
            serde_json::from_str(r#"{ "kind": "repeat", "mode": "track" }"#).unwrap();
        let toggle: MediaAction = serde_json::from_str(r#"{ "kind": "playPause" }"#).unwrap();

        assert_eq!(seek, MediaAction::Seek { position: 1500.0 });
        assert_eq!(
            repeat,
            MediaAction::Repeat {
                mode: Repeat::Track
            }
        );
        assert_eq!(toggle, MediaAction::PlayPause);
    }

    #[test]
    fn repeat_modes_map_both_ways() {
        for repeat in [Repeat::Off, Repeat::Track, Repeat::List] {
            assert_eq!(Repeat::from(RepeatMode::from(repeat)), repeat);
        }
    }

    #[test]
    fn now_playing_is_sent_in_camel_case() {
        let controls = serde_json::to_value(Controls {
            play_pause: true,
            ..Controls::default()
        })
        .unwrap();

        assert_eq!(controls["playPause"], true);
    }
}

//! The system's media controls: media keys, and the now-playing display that
//! desktops and lock screens show (MPRIS on Linux, and the equivalents on macOS
//! and Windows).
//!
//! Key presses are not acted on here. They are forwarded to the UI as
//! [`MediaCommand`]s, which presses its own Play and Stop, so the player state,
//! the sleep timer and everything else stay on the one code path.

use std::cell::RefCell;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};
use tauri::{AppHandle, Emitter, Manager};

/// The event the UI listens to for [`MediaCommand`]s.
pub const MEDIA_EVENT: &str = "media:command";

/// Shown when no song is known yet.
const STATION: &str = "Nightwave Plaza";

/// What a media key asks the player to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum MediaCommand {
    Play,
    Stop,
    Toggle,
}

/// What the app does about an event from the system's media controls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    Player(MediaCommand),
    /// Bring the window to the front.
    Raise,
    Quit,
}

/// A live stream can't be paused, skipped or sought. Pause means stop, as it does
/// on the website, and the rest is ignored.
fn action_for(event: &MediaControlEvent) -> Option<Action> {
    match event {
        MediaControlEvent::Play => Some(Action::Player(MediaCommand::Play)),
        MediaControlEvent::Pause | MediaControlEvent::Stop => {
            Some(Action::Player(MediaCommand::Stop))
        }
        MediaControlEvent::Toggle => Some(Action::Player(MediaCommand::Toggle)),
        MediaControlEvent::Raise => Some(Action::Raise),
        MediaControlEvent::Quit => Some(Action::Quit),
        _ => None,
    }
}

/// What the UI reports as playing.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Cover art URL.
    pub artwork: String,
    /// Song length in seconds.
    pub length: f64,
    pub playing: bool,
}

impl NowPlaying {
    fn title(&self) -> &str {
        non_empty(&self.title).unwrap_or(STATION)
    }

    /// The cover, if it is something a desktop shell should be fetching.
    fn artwork(&self) -> Option<&str> {
        non_empty(&self.artwork).filter(|url| url.starts_with("https://"))
    }

    fn duration(&self) -> Option<Duration> {
        (self.length.is_finite() && self.length > 0.0)
            .then(|| Duration::try_from_secs_f64(self.length).ok())
            .flatten()
    }

    fn playback(&self) -> MediaPlayback {
        if self.playing {
            // No position: the song started whenever the station started it.
            MediaPlayback::Playing { progress: None }
        } else {
            MediaPlayback::Stopped
        }
    }
}

fn non_empty(text: &str) -> Option<&str> {
    let text = text.trim();
    (!text.is_empty()).then_some(text)
}

thread_local! {
    /// The controls live on the main thread: macOS and Windows require it, and it
    /// spares the others a lock.
    static CONTROLS: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
}

/// Register with the system's media controls. Call once, from the main thread.
///
/// Media keys are a convenience, so failure is logged and otherwise ignored: a
/// session without D-Bus, say, still gets a working player.
pub fn install(app: &AppHandle) {
    match connect(app) {
        Ok(controls) => CONTROLS.with(|slot| *slot.borrow_mut() = Some(controls)),
        Err(e) => tracing::warn!("media keys are unavailable: {e}"),
    }
}

fn connect(app: &AppHandle) -> Result<MediaControls, String> {
    let config = PlatformConfig {
        display_name: &app.package_info().name,
        dbus_name: "plaza_desktop",
        hwnd: window_handle(app)?,
    };
    let mut controls = MediaControls::new(config).map_err(|e| format!("{e:?}"))?;

    let app = app.clone();
    controls
        .attach(move |event| match action_for(&event) {
            Some(Action::Player(command)) => {
                if let Err(e) = app.emit(MEDIA_EVENT, command) {
                    tracing::warn!("could not deliver a media key: {e}");
                }
            }
            Some(Action::Raise) => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.unminimize();
                    let _ = window.set_focus();
                }
            }
            Some(Action::Quit) => app.exit(0),
            None => {}
        })
        .map_err(|e| format!("{e:?}"))?;

    Ok(controls)
}

/// Windows ties media controls to a window; the other platforms take none.
#[cfg(windows)]
fn window_handle(app: &AppHandle) -> Result<Option<*mut std::ffi::c_void>, String> {
    let window = app
        .get_webview_window("main")
        .ok_or("the main window does not exist yet")?;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?;
    Ok(Some(hwnd.0.cast()))
}

#[cfg(not(windows))]
#[allow(clippy::unnecessary_wraps)] // Same signature as the Windows version.
fn window_handle(_app: &AppHandle) -> Result<Option<*mut std::ffi::c_void>, String> {
    Ok(None)
}

/// Show `now` in the system's now-playing display. Callable from any thread.
pub fn update(app: &AppHandle, now: NowPlaying) {
    let result = app.run_on_main_thread(move || {
        CONTROLS.with(|slot| {
            let mut slot = slot.borrow_mut();
            let Some(controls) = slot.as_mut() else {
                return;
            };
            let metadata = MediaMetadata {
                title: Some(now.title()),
                artist: non_empty(&now.artist),
                album: non_empty(&now.album),
                cover_url: now.artwork(),
                duration: now.duration(),
            };
            if let Err(e) = controls.set_metadata(metadata) {
                tracing::debug!("could not publish now-playing metadata: {e:?}");
            }
            if let Err(e) = controls.set_playback(now.playback()) {
                tracing::debug!("could not publish the playback state: {e:?}");
            }
        });
    });
    if let Err(e) = result {
        tracing::debug!("could not reach the main thread: {e}");
    }
}

#[cfg(test)]
mod tests {
    use souvlaki::SeekDirection;

    use super::*;

    #[test]
    fn keys_map_onto_what_a_live_stream_can_do() {
        use MediaCommand::{Play, Stop, Toggle};

        assert_eq!(
            action_for(&MediaControlEvent::Play),
            Some(Action::Player(Play))
        );
        assert_eq!(
            action_for(&MediaControlEvent::Pause),
            Some(Action::Player(Stop))
        );
        assert_eq!(
            action_for(&MediaControlEvent::Stop),
            Some(Action::Player(Stop))
        );
        assert_eq!(
            action_for(&MediaControlEvent::Toggle),
            Some(Action::Player(Toggle))
        );
        assert_eq!(action_for(&MediaControlEvent::Raise), Some(Action::Raise));
        assert_eq!(action_for(&MediaControlEvent::Quit), Some(Action::Quit));
    }

    #[test]
    fn keys_a_live_stream_has_no_use_for_are_ignored() {
        for event in [
            MediaControlEvent::Next,
            MediaControlEvent::Previous,
            MediaControlEvent::Seek(SeekDirection::Forward),
            MediaControlEvent::SetVolume(0.5),
            MediaControlEvent::OpenUri("https://example.com/a.mp3".to_owned()),
        ] {
            assert_eq!(action_for(&event), None, "{event:?}");
        }
    }

    #[test]
    fn commands_reach_the_ui_as_lowercase_words() {
        assert_eq!(
            serde_json::to_string(&MediaCommand::Toggle).unwrap(),
            "\"toggle\""
        );
    }

    #[test]
    fn a_full_report_is_passed_on() {
        let now: NowPlaying = serde_json::from_value(serde_json::json!({
            "title": "Visions II",
            "artist": "Windows96",
            "album": "One Hundred Mornings",
            "artwork": "https://media.plaza.one/artworks/a.jpg",
            "length": 214,
            "playing": true,
        }))
        .unwrap();

        assert_eq!(now.title(), "Visions II");
        assert_eq!(
            now.artwork(),
            Some("https://media.plaza.one/artworks/a.jpg")
        );
        assert_eq!(now.duration(), Some(Duration::from_secs(214)));
        assert_eq!(now.playback(), MediaPlayback::Playing { progress: None });
    }

    #[test]
    fn an_empty_report_falls_back_to_the_station() {
        let now: NowPlaying = serde_json::from_str("{}").unwrap();

        assert_eq!(now.title(), STATION);
        assert_eq!(now.artwork(), None);
        assert_eq!(now.duration(), None);
        assert_eq!(now.playback(), MediaPlayback::Stopped);
    }

    #[test]
    fn blank_and_unusable_fields_are_dropped() {
        let now = NowPlaying {
            title: "   ".to_owned(),
            artwork: "http://media.plaza.one/a.jpg".to_owned(),
            ..NowPlaying::default()
        };
        assert_eq!(now.title(), STATION);
        assert_eq!(now.artwork(), None);

        for artwork in [
            "file:///home/me/secret.png",
            "/artworks/a.jpg",
            "javascript:1",
        ] {
            let now = NowPlaying {
                artwork: artwork.to_owned(),
                ..NowPlaying::default()
            };
            assert_eq!(now.artwork(), None, "{artwork}");
        }
    }

    #[test]
    fn nonsense_lengths_give_no_duration() {
        for length in [0.0, -5.0, f64::NAN, f64::INFINITY, f64::MAX] {
            let now = NowPlaying {
                length,
                ..NowPlaying::default()
            };
            assert_eq!(now.duration(), None, "{length}");
        }
    }
}

//! Audio playback for the UI, on top of `plaza-audio`.
//!
//! The webview never touches audio. It sends commands (play the stream, play a
//! preview, stop, set the volume) and listens for [`AudioEvent`]s describing what
//! each channel is doing. That keeps playback independent of whatever media
//! support the platform's webview happens to have.
//!
//! There are two channels, mirroring the website's two `<audio>` elements: the live
//! stream and song previews. They are separate outputs and can play at once.
//!
//! `plaza_audio::Player` is not `Send` (it owns the output stream), so everything
//! lives on one dedicated thread and is driven through [`AudioHandle`]. The state
//! machine itself is [`Mixer`], which is plain synchronous code.

use std::sync::mpsc::{self, Sender};

use plaza_audio::{Player, PlayerEvent, SampleTap, StreamQuality};
use serde::{Deserialize, Serialize};

/// Which of the two outputs an event or command concerns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Channel {
    /// The radio stream.
    Live,
    /// A song preview.
    Preview,
}

/// What a channel is doing, in the UI's terms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaybackState {
    /// Not playing.
    Idle,
    /// Connecting, buffering, or reconnecting after a drop.
    Loading,
    /// Audio is coming out.
    Playing,
}

/// A state change on one channel, sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioEvent {
    /// The channel that changed.
    pub channel: Channel,
    /// Its new state.
    pub state: PlaybackState,
    /// Set when the channel went idle because playback failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Something a channel can be asked to play.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The radio stream at the given quality.
    Live(StreamQuality),
    /// A finite clip at a URL.
    Preview(String),
}

/// The stream format chosen in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StreamFormat {
    /// Adaptive AAC over HLS.
    Hls,
    /// A direct MP3 stream.
    Mp3,
}

/// Map the two Settings toggles onto a stream.
///
/// Low quality always means the 96 kbps MP3 stream: the HLS source plays the
/// top variant and has no reduced-bandwidth mode of its own.
pub fn stream_quality(format: StreamFormat, low_quality: bool) -> StreamQuality {
    match (format, low_quality) {
        (_, true) => StreamQuality::Mp3Low,
        (StreamFormat::Hls, false) => StreamQuality::Hls,
        (StreamFormat::Mp3, false) => StreamQuality::Mp3,
    }
}

/// Receives the events of one playback session.
pub type SessionEvents = Box<dyn Fn(PlayerEvent) + Send + Sync>;

/// One audio output: a device handle that plays one thing at a time.
///
/// The seam between [`Mixer`] and `plaza-audio`, so the state machine can be
/// tested without a sound card.
pub trait Output {
    /// Start `source` at `volume`, replacing whatever was playing. `events` is
    /// called from the audio thread for this session only.
    ///
    /// # Errors
    /// A message describing why playback could not start.
    fn play(&mut self, source: &Source, volume: f32, events: SessionEvents) -> Result<(), String>;
    /// Stop playback. A no-op when nothing is playing.
    fn stop(&mut self);
    /// Change the volume of the current and later sessions.
    fn set_volume(&mut self, volume: f32);
}

impl Output for Player {
    fn play(&mut self, source: &Source, volume: f32, events: SessionEvents) -> Result<(), String> {
        self.on_event(events);
        Player::set_volume(self, volume);
        match source {
            Source::Live(quality) => self.start_live(*quality),
            Source::Preview(url) => self.start_preview(url.clone()),
        }
        .map_err(|e| e.to_string())
    }

    fn stop(&mut self) {
        Player::stop(self);
    }

    fn set_volume(&mut self, volume: f32) {
        Player::set_volume(self, volume);
    }
}

/// Opens an [`Output`] for a channel on demand.
pub type OpenOutput = Box<dyn FnMut(Channel) -> Result<Box<dyn Output>, String>>;

/// A message for the audio thread.
#[derive(Debug)]
pub enum Command {
    /// Start playing `source` on `channel`.
    Play {
        /// The channel to play on.
        channel: Channel,
        /// What to play.
        source: Source,
    },
    /// Stop `channel`.
    Stop(Channel),
    /// Set the volume of both channels, `0.0..=1.0`.
    SetVolume(f32),
    /// An event from a playback session, routed back so all state changes happen
    /// on one thread. `session` identifies which `Play` it belongs to.
    Session {
        /// The channel the session ran on.
        channel: Channel,
        /// The session's number.
        session: u64,
        /// What happened.
        event: PlayerEvent,
    },
}

#[derive(Default)]
struct Slot {
    /// Opened on first use, and dropped after a failure so the next attempt opens
    /// the device afresh (it may have been unplugged, or plugged in since).
    output: Option<Box<dyn Output>>,
    /// Bumped on every play and stop; events from older sessions are ignored.
    session: u64,
    state: Option<PlaybackState>,
}

/// The playback state machine for both channels.
pub struct Mixer {
    open: OpenOutput,
    commands: Sender<Command>,
    emit: Box<dyn Fn(AudioEvent)>,
    volume: f32,
    live: Slot,
    preview: Slot,
}

impl Mixer {
    /// A mixer that opens outputs with `open`, reports through `emit`, and has its
    /// sessions send their events to `commands`.
    pub fn new(
        open: OpenOutput,
        commands: Sender<Command>,
        emit: impl Fn(AudioEvent) + 'static,
    ) -> Self {
        Self {
            open,
            commands,
            emit: Box::new(emit),
            volume: 1.0,
            live: Slot::default(),
            preview: Slot::default(),
        }
    }

    /// Apply one command.
    pub fn handle(&mut self, command: Command) {
        match command {
            Command::Play { channel, source } => self.play(channel, &source),
            Command::Stop(channel) => self.stop(channel),
            Command::SetVolume(volume) => self.set_volume(volume),
            Command::Session {
                channel,
                session,
                event,
            } => self.session_event(channel, session, event),
        }
    }

    fn slot(&mut self, channel: Channel) -> &mut Slot {
        match channel {
            Channel::Live => &mut self.live,
            Channel::Preview => &mut self.preview,
        }
    }

    fn play(&mut self, channel: Channel, source: &Source) {
        let volume = self.volume;
        let slot = self.slot(channel);
        slot.session += 1;
        let session = slot.session;
        self.transition(channel, PlaybackState::Loading, None);

        let started = self.start(channel, session, source, volume);
        if let Err(message) = started {
            tracing::warn!("{channel:?} playback could not start: {message}");
            self.slot(channel).output = None;
            self.transition(channel, PlaybackState::Idle, Some(message));
        }
    }

    fn start(
        &mut self,
        channel: Channel,
        session: u64,
        source: &Source,
        volume: f32,
    ) -> Result<(), String> {
        if self.slot(channel).output.is_none() {
            let output = (self.open)(channel)?;
            self.slot(channel).output = Some(output);
        }

        let commands = self.commands.clone();
        let events: SessionEvents = Box::new(move |event| {
            // The mixer going away just means the app is shutting down.
            let _ = commands.send(Command::Session {
                channel,
                session,
                event,
            });
        });

        match self.slot(channel).output.as_mut() {
            Some(output) => output.play(source, volume, events),
            None => Err("audio output unavailable".to_owned()),
        }
    }

    fn stop(&mut self, channel: Channel) {
        let slot = self.slot(channel);
        slot.session += 1;
        if let Some(output) = slot.output.as_mut() {
            output.stop();
        }
        self.transition(channel, PlaybackState::Idle, None);
    }

    fn set_volume(&mut self, volume: f32) {
        // NaN would otherwise sail through `clamp`.
        let volume = if volume.is_finite() {
            volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.volume = volume;
        for slot in [&mut self.live, &mut self.preview] {
            if let Some(output) = slot.output.as_mut() {
                output.set_volume(volume);
            }
        }
    }

    fn session_event(&mut self, channel: Channel, session: u64, event: PlayerEvent) {
        if self.slot(channel).session != session {
            return;
        }
        match event {
            PlayerEvent::Connecting => self.transition(channel, PlaybackState::Loading, None),
            PlayerEvent::Playing => self.transition(channel, PlaybackState::Playing, None),
            PlayerEvent::Finished => self.transition(channel, PlaybackState::Idle, None),
            PlayerEvent::Failed(message) => {
                self.transition(channel, PlaybackState::Idle, Some(message));
            }
            // `PlayerEvent` is non-exhaustive; an event we don't know changes nothing.
            _ => {}
        }
    }

    /// Record the new state and tell the UI, unless nothing changed.
    fn transition(&mut self, channel: Channel, state: PlaybackState, error: Option<String>) {
        let slot = self.slot(channel);
        if slot.state == Some(state) && error.is_none() {
            return;
        }
        slot.state = Some(state);
        (self.emit)(AudioEvent {
            channel,
            state,
            error,
        });
    }
}

/// A handle to the audio thread. Cheap to clone; commands are fire-and-forget and
/// their outcome arrives as [`AudioEvent`]s.
#[derive(Clone)]
pub struct AudioHandle {
    commands: Sender<Command>,
}

impl AudioHandle {
    /// Start the audio thread. Events are delivered to `emit` on that thread, and
    /// the live stream's audio is copied into `tap` as it plays.
    ///
    /// No audio device is opened until something is played, so a machine without
    /// one still starts; the failure surfaces as an event on the first play.
    ///
    /// # Errors
    /// Fails only if the thread cannot be spawned.
    pub fn spawn(
        tap: SampleTap,
        emit: impl Fn(AudioEvent) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (commands, inbox) = mpsc::channel();
        let for_mixer = commands.clone();
        std::thread::Builder::new()
            .name("plaza-desktop-audio".to_owned())
            .spawn(move || {
                let open: OpenOutput = Box::new(move |channel| {
                    let mut player = Player::new().map_err(|e| e.to_string())?;
                    // Only the stream is visualized; a preview would muddy it.
                    if channel == Channel::Live {
                        player.set_tap(tap.clone());
                    }
                    Ok(Box::new(player) as Box<dyn Output>)
                });
                let mut mixer = Mixer::new(open, for_mixer, emit);
                // Ends when every handle and every session callback is gone.
                while let Ok(command) = inbox.recv() {
                    mixer.handle(command);
                }
            })?;
        Ok(Self { commands })
    }

    /// Queue a command for the audio thread.
    pub fn send(&self, command: Command) {
        if self.commands.send(command).is_err() {
            tracing::error!("the audio thread has exited; command dropped");
        }
    }
}

/// The only place previews are served from.
const PREVIEW_HOST: &str = "media.plaza.one";

/// Check that `url` is a preview clip on Plaza's media host before fetching it.
///
/// # Errors
/// A message naming the problem, suitable for showing to the user.
pub fn validate_preview_url(url: &str) -> Result<(), String> {
    let parsed = reqwest::Url::parse(url).map_err(|_| "not a valid URL".to_owned())?;
    let trusted = parsed.scheme() == "https"
        && parsed.host_str() == Some(PREVIEW_HOST)
        && parsed.port().is_none()
        && parsed.username().is_empty()
        && parsed.password().is_none();
    if trusted {
        Ok(())
    } else {
        Err(format!("previews are only played from {PREVIEW_HOST}"))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::mpsc::Receiver;
    use std::sync::{Arc, Mutex};

    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    enum Call {
        Play(Source, f32),
        Stop,
        Volume(f32),
    }

    /// Records what the mixer asks of it and keeps the last session's callback so
    /// a test can play the part of the audio thread.
    #[derive(Default, Clone)]
    struct Probe {
        calls: Arc<Mutex<Vec<Call>>>,
        session: Arc<Mutex<Option<SessionEvents>>>,
        refuse_play: Arc<Mutex<Option<String>>>,
    }

    impl Probe {
        fn calls(&self) -> Vec<Call> {
            self.calls.lock().unwrap().clone()
        }

        fn fire(&self, event: PlayerEvent) {
            (self.session.lock().unwrap().as_ref().expect("no session"))(event);
        }
    }

    struct FakeOutput(Probe);

    impl Output for FakeOutput {
        fn play(
            &mut self,
            source: &Source,
            volume: f32,
            events: SessionEvents,
        ) -> Result<(), String> {
            if let Some(reason) = self.0.refuse_play.lock().unwrap().clone() {
                return Err(reason);
            }
            self.0
                .calls
                .lock()
                .unwrap()
                .push(Call::Play(source.clone(), volume));
            *self.0.session.lock().unwrap() = Some(events);
            Ok(())
        }

        fn stop(&mut self) {
            self.0.calls.lock().unwrap().push(Call::Stop);
        }

        fn set_volume(&mut self, volume: f32) {
            self.0.calls.lock().unwrap().push(Call::Volume(volume));
        }
    }

    struct Rig {
        mixer: Mixer,
        inbox: Receiver<Command>,
        events: Rc<RefCell<Vec<AudioEvent>>>,
        opened: Rc<RefCell<Vec<Probe>>>,
        device_missing: Rc<RefCell<bool>>,
    }

    impl Rig {
        fn new() -> Self {
            let (commands, inbox) = mpsc::channel();
            let events = Rc::new(RefCell::new(Vec::new()));
            let opened = Rc::new(RefCell::new(Vec::<Probe>::new()));
            let device_missing = Rc::new(RefCell::new(false));

            let open: OpenOutput = {
                let opened = Rc::clone(&opened);
                let device_missing = Rc::clone(&device_missing);
                Box::new(move |_channel| {
                    if *device_missing.borrow() {
                        return Err("no output device".to_owned());
                    }
                    let probe = Probe::default();
                    opened.borrow_mut().push(probe.clone());
                    Ok(Box::new(FakeOutput(probe)) as Box<dyn Output>)
                })
            };
            let emit = {
                let events = Rc::clone(&events);
                move |event| events.borrow_mut().push(event)
            };

            Self {
                mixer: Mixer::new(open, commands, emit),
                inbox,
                events,
                opened,
                device_missing,
            }
        }

        fn play_live(&mut self) {
            self.mixer.handle(Command::Play {
                channel: Channel::Live,
                source: Source::Live(StreamQuality::Mp3),
            });
        }

        /// Deliver the session events queued by fake outputs, as the thread's loop
        /// would.
        fn pump(&mut self) {
            while let Ok(command) = self.inbox.try_recv() {
                self.mixer.handle(command);
            }
        }

        fn output(&self, index: usize) -> Probe {
            self.opened.borrow()[index].clone()
        }

        fn states(&self) -> Vec<(Channel, PlaybackState)> {
            self.events
                .borrow()
                .iter()
                .map(|e| (e.channel, e.state))
                .collect()
        }

        fn last_error(&self) -> Option<String> {
            self.events.borrow().last().and_then(|e| e.error.clone())
        }
    }

    use Channel::{Live, Preview};
    use PlaybackState::{Idle, Loading, Playing};

    #[test]
    fn play_goes_loading_then_playing_when_audio_arrives() {
        let mut rig = Rig::new();
        rig.play_live();
        assert_eq!(rig.states(), [(Live, Loading)]);

        rig.output(0).fire(PlayerEvent::Connecting);
        rig.output(0).fire(PlayerEvent::Playing);
        rig.pump();

        assert_eq!(rig.states(), [(Live, Loading), (Live, Playing)]);
        assert_eq!(
            rig.output(0).calls(),
            [Call::Play(Source::Live(StreamQuality::Mp3), 1.0)]
        );
    }

    #[test]
    fn a_dropped_stream_shows_loading_again_until_it_recovers() {
        let mut rig = Rig::new();
        rig.play_live();
        for event in [
            PlayerEvent::Playing,
            PlayerEvent::Connecting,
            PlayerEvent::Connecting,
            PlayerEvent::Playing,
        ] {
            rig.output(0).fire(event);
        }
        rig.pump();

        assert_eq!(
            rig.states(),
            [
                (Live, Loading),
                (Live, Playing),
                (Live, Loading),
                (Live, Playing)
            ]
        );
    }

    #[test]
    fn stop_goes_idle_and_silences_the_old_session() {
        let mut rig = Rig::new();
        rig.play_live();
        rig.mixer.handle(Command::Stop(Live));
        // The audio thread may still have had an event in flight.
        rig.output(0).fire(PlayerEvent::Playing);
        rig.pump();

        assert_eq!(rig.states(), [(Live, Loading), (Live, Idle)]);
        assert_eq!(rig.output(0).calls().last(), Some(&Call::Stop));
    }

    #[test]
    fn events_from_a_replaced_session_are_ignored() {
        let mut rig = Rig::new();
        rig.play_live();
        let first = rig.output(0).session.lock().unwrap().take().unwrap();
        rig.play_live();

        first(PlayerEvent::Failed("stale".into()));
        rig.pump();

        assert_eq!(rig.states(), [(Live, Loading)]);
        assert_eq!(rig.last_error(), None);
        // The device is reused, not reopened, across sessions.
        assert_eq!(rig.opened.borrow().len(), 1);
    }

    #[test]
    fn a_failed_stream_goes_idle_with_the_reason() {
        let mut rig = Rig::new();
        rig.play_live();
        rig.output(0)
            .fire(PlayerEvent::Failed("unsupported codec".into()));
        rig.pump();

        assert_eq!(rig.states(), [(Live, Loading), (Live, Idle)]);
        assert_eq!(rig.last_error().as_deref(), Some("unsupported codec"));
    }

    #[test]
    fn a_missing_device_is_reported_and_retried_on_the_next_play() {
        let mut rig = Rig::new();
        *rig.device_missing.borrow_mut() = true;
        rig.play_live();

        assert_eq!(rig.states(), [(Live, Loading), (Live, Idle)]);
        assert_eq!(rig.last_error().as_deref(), Some("no output device"));

        // Headphones get plugged in.
        *rig.device_missing.borrow_mut() = false;
        rig.play_live();
        rig.output(0).fire(PlayerEvent::Playing);
        rig.pump();

        assert_eq!(rig.states().last(), Some(&(Live, Playing)));
    }

    #[test]
    fn an_output_that_refuses_to_play_is_reopened_next_time() {
        let mut rig = Rig::new();
        rig.play_live();
        *rig.output(0).refuse_play.lock().unwrap() = Some("device vanished".to_owned());

        rig.play_live();
        assert_eq!(rig.last_error().as_deref(), Some("device vanished"));

        rig.play_live();
        assert_eq!(rig.opened.borrow().len(), 2);
        assert_eq!(rig.states().last(), Some(&(Live, Loading)));
    }

    #[test]
    fn a_preview_plays_alongside_the_stream_and_ends_on_its_own() {
        let mut rig = Rig::new();
        rig.play_live();
        rig.output(0).fire(PlayerEvent::Playing);
        rig.mixer.handle(Command::Play {
            channel: Preview,
            source: Source::Preview("https://media.plaza.one/previews/a.mp3".into()),
        });
        rig.output(1).fire(PlayerEvent::Playing);
        rig.output(1).fire(PlayerEvent::Finished);
        rig.pump();

        assert_eq!(
            rig.states(),
            [
                (Live, Loading),
                (Preview, Loading),
                (Live, Playing),
                (Preview, Playing),
                (Preview, Idle)
            ]
        );
        // The stream was never interrupted.
        assert!(!rig.output(0).calls().contains(&Call::Stop));
    }

    #[test]
    fn volume_reaches_open_outputs_and_later_sessions() {
        let mut rig = Rig::new();
        rig.mixer.handle(Command::SetVolume(0.25));
        rig.play_live();
        rig.mixer.handle(Command::SetVolume(0.5));

        assert_eq!(
            rig.output(0).calls(),
            [
                Call::Play(Source::Live(StreamQuality::Mp3), 0.25),
                Call::Volume(0.5)
            ]
        );
    }

    #[test]
    fn volume_is_clamped_and_survives_nonsense() {
        let mut rig = Rig::new();
        rig.play_live();
        for volume in [7.0, -1.0, f32::NAN, f32::INFINITY] {
            rig.mixer.handle(Command::SetVolume(volume));
        }

        assert_eq!(
            rig.output(0).calls()[1..],
            [
                Call::Volume(1.0),
                Call::Volume(0.0),
                Call::Volume(0.0),
                Call::Volume(0.0)
            ]
        );
    }

    #[test]
    fn stopping_an_idle_channel_reports_idle_once() {
        let mut rig = Rig::new();
        rig.mixer.handle(Command::Stop(Preview));
        rig.mixer.handle(Command::Stop(Preview));

        assert_eq!(rig.states(), [(Preview, Idle)]);
    }

    #[test]
    fn settings_map_onto_streams() {
        use StreamFormat::{Hls, Mp3};
        assert_eq!(stream_quality(Hls, false), StreamQuality::Hls);
        assert_eq!(stream_quality(Mp3, false), StreamQuality::Mp3);
        assert_eq!(stream_quality(Hls, true), StreamQuality::Mp3Low);
        assert_eq!(stream_quality(Mp3, true), StreamQuality::Mp3Low);
    }

    #[test]
    fn previews_must_come_from_plazas_media_host() {
        assert!(validate_preview_url("https://media.plaza.one/previews/52ca6275.mp3").is_ok());

        for url in [
            "",
            "media.plaza.one/previews/a.mp3",
            "http://media.plaza.one/previews/a.mp3",
            "https://media.plaza.one.evil.example/a.mp3",
            "https://evil.example/media.plaza.one/a.mp3",
            "https://user:pass@media.plaza.one/a.mp3",
            "https://media.plaza.one:8443/a.mp3",
            "file:///etc/passwd",
        ] {
            assert!(
                validate_preview_url(url).is_err(),
                "{url:?} should be refused"
            );
        }
    }

    #[test]
    fn events_serialize_the_way_the_ui_reads_them() {
        let event = AudioEvent {
            channel: Live,
            state: Playing,
            error: None,
        };
        assert_eq!(
            serde_json::to_value(event).unwrap(),
            serde_json::json!({ "channel": "live", "state": "playing" })
        );

        let failed = AudioEvent {
            channel: Preview,
            state: Idle,
            error: Some("gone".into()),
        };
        assert_eq!(
            serde_json::to_value(failed).unwrap(),
            serde_json::json!({ "channel": "preview", "state": "idle", "error": "gone" })
        );
    }
}

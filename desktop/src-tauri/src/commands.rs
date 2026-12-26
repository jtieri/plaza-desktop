//! The commands the webview can invoke.

use tauri::{AppHandle, State};

use crate::api::{ApiBridge, ApiRequest, ApiResponse, BridgeError};
use crate::audio::{self, AudioHandle, Channel, Command, Source, StreamFormat};
use crate::links;
use crate::media::{self, NowPlaying};
use crate::spectrum::SpectrumHandle;

/// Perform a Plaza API request on the UI's behalf.
#[tauri::command]
pub async fn api_request(
    bridge: State<'_, ApiBridge>,
    request: ApiRequest,
) -> Result<ApiResponse, BridgeError> {
    bridge.request(request).await
}

/// Whether a saved sign-in exists, so the UI knows to fetch the user.
#[tauri::command]
pub fn has_session(bridge: State<'_, ApiBridge>) -> bool {
    bridge.session().is_signed_in()
}

/// Forget the saved sign-in.
#[tauri::command]
pub async fn clear_session(bridge: State<'_, ApiBridge>) -> Result<(), BridgeError> {
    bridge.session().sign_out().await;
    Ok(())
}

/// Start the radio stream in the format and quality chosen in Settings.
#[tauri::command]
pub fn audio_play(audio: State<'_, AudioHandle>, format: StreamFormat, low_quality: bool) {
    audio.send(Command::Play {
        channel: Channel::Live,
        source: Source::Live(audio::stream_quality(format, low_quality)),
    });
}

/// Stop the radio stream.
#[tauri::command]
pub fn audio_stop(audio: State<'_, AudioHandle>) {
    audio.send(Command::Stop(Channel::Live));
}

/// Play a song preview. Only clips on Plaza's media host are accepted.
#[tauri::command]
pub fn audio_play_preview(audio: State<'_, AudioHandle>, url: String) -> Result<(), String> {
    audio::validate_preview_url(&url)?;
    audio.send(Command::Play {
        channel: Channel::Preview,
        source: Source::Preview(url),
    });
    Ok(())
}

/// Stop the song preview.
#[tauri::command]
pub fn audio_stop_preview(audio: State<'_, AudioHandle>) {
    audio.send(Command::Stop(Channel::Preview));
}

/// Set the volume of both the stream and previews, from `0.0` to `1.0`.
#[tauri::command]
pub fn audio_set_volume(audio: State<'_, AudioHandle>, volume: f32) {
    audio.send(Command::SetVolume(volume));
}

/// Turn the visualizer's spectrum frames on or off. They cost an FFT thirty times a
/// second, so the UI only asks for them while there is something to draw.
#[tauri::command]
pub fn audio_set_spectrum(spectrum: State<'_, SpectrumHandle>, enabled: bool) {
    spectrum.set_enabled(enabled);
}

/// Tell the system's media controls what is playing.
#[tauri::command]
pub fn media_update(app: AppHandle, now_playing: NowPlaying) {
    media::update(&app, now_playing);
}

/// Open a web or mail link with the system's handler for it.
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    links::open_external(&url)
}

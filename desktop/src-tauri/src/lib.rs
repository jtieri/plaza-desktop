//! Plaza Desktop: the Nightwave Plaza web client in a native window.
//!
//! The UI is the station's own Vue application, bundled into the binary. This crate
//! is the native half: it owns the window and, through Tauri commands, everything the
//! webview should not or cannot do itself.
//!
//! - [`api`] forwards REST calls, which the webview's origin is not allowed to make.
//! - [`session`] holds the bearer token and keeps it out of the webview.
//! - [`audio`] plays the stream and previews, so playback does not depend on the
//!   webview's media support.
//! - [`spectrum`] analyses what is playing for the player's visualizer.
//! - [`media`] connects the system's media keys and now-playing display.
//! - [`links`] sends links to the system's browser and keeps the webview at home.

pub mod api;
pub mod audio;
#[cfg(debug_assertions)]
mod automation;
mod commands;
pub mod links;
pub mod media;
pub mod session;
pub mod spectrum;

use tauri::{Emitter, Manager};
use tracing_subscriber::EnvFilter;

use crate::api::{ApiBridge, PLAZA_API_URL};
use crate::audio::AudioHandle;
use crate::session::{KeyringStore, Session};
use crate::spectrum::{SpectrumHandle, FFT_SIZE};

/// The event the UI listens to for [`audio::AudioEvent`]s.
pub const AUDIO_EVENT: &str = "audio:state";

/// The event carrying the visualizer's bar heights, one byte per bar.
pub const SPECTRUM_EVENT: &str = "audio:spectrum";

/// What gets logged unless `RUST_LOG` says otherwise: this project's crates at
/// `info`, everything else only when something is wrong.
const DEFAULT_LOG_FILTER: &str = "warn,plaza_desktop=info,plaza_audio=info,plaza_api=info";

/// Log to stderr. A second call, or another subscriber already being installed,
/// is harmless.
fn init_logging() {
    let filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .try_init();
}

/// Build and run the application, blocking until its last window closes.
///
/// # Panics
/// Panics if the webview runtime cannot start, which leaves nothing to show an
/// error in.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    init_logging();

    let builder = tauri::Builder::default();

    #[cfg(debug_assertions)]
    let builder =
        builder.on_page_load(|webview, payload| automation::on_page_load(webview, payload.event()));

    builder
        .plugin(
            tauri::plugin::Builder::<tauri::Wry>::new("stay-home")
                .on_navigation(|_webview, url| {
                    let allowed = links::is_app_url(url);
                    if !allowed {
                        tracing::warn!("kept the webview from navigating to {url}");
                    }
                    allowed
                })
                .build(),
        )
        .setup(|app| {
            let base = reqwest::Url::parse(PLAZA_API_URL)?;
            let bridge = ApiBridge::new(base, Session::restore(KeyringStore))?;
            app.manage(bridge);

            let tap = plaza_audio::SampleTap::new(FFT_SIZE);

            let handle = app.handle().clone();
            let spectrum = SpectrumHandle::spawn(tap.clone(), move |frame| {
                // A dropped frame is replaced by the next one 33 ms later.
                let _ = handle.emit(SPECTRUM_EVENT, frame);
            })?;
            app.manage(spectrum);

            let handle = app.handle().clone();
            let audio = AudioHandle::spawn(tap, move |event| {
                if let Err(e) = handle.emit(AUDIO_EVENT, event) {
                    tracing::warn!("could not deliver an audio event: {e}");
                }
            })?;
            app.manage(audio);

            media::install(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::api_request,
            commands::has_session,
            commands::clear_session,
            commands::audio_play,
            commands::audio_stop,
            commands::audio_play_preview,
            commands::audio_stop_preview,
            commands::audio_set_volume,
            commands::audio_set_spectrum,
            commands::media_update,
            commands::open_external,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the Plaza Desktop window");
}

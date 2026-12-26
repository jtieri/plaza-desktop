//! Plaza Desktop: the Nightwave Plaza web client in a native window.
//!
//! The UI is the station's own Vue application, bundled into the binary. This crate
//! is the native half: it owns the window and, through Tauri commands, everything the
//! webview should not or cannot do itself.
//!
//! - [`api`] forwards REST calls, which the webview's origin is not allowed to make.
//! - [`session`] holds the bearer token and keeps it out of the webview.

pub mod api;
#[cfg(debug_assertions)]
mod automation;
mod commands;
pub mod session;

use tauri::Manager;

use crate::api::{ApiBridge, PLAZA_API_URL};
use crate::session::{KeyringStore, Session};

/// Build and run the application, blocking until its last window closes.
///
/// # Panics
/// Panics if the webview runtime cannot start, which leaves nothing to show an
/// error in.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();

    #[cfg(debug_assertions)]
    let builder =
        builder.on_page_load(|webview, payload| automation::on_page_load(webview, payload.event()));

    builder
        .setup(|app| {
            let base = reqwest::Url::parse(PLAZA_API_URL)?;
            let bridge = ApiBridge::new(base, Session::restore(KeyringStore))?;
            app.manage(bridge);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::api_request,
            commands::has_session,
            commands::clear_session,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start the Plaza Desktop window");
}

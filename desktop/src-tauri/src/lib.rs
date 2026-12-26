//! Plaza Desktop: the Nightwave Plaza web client in a native window.
//!
//! The UI is the station's own Vue application, bundled into the binary. This crate
//! is the native half: it owns the window and, through Tauri commands, everything the
//! webview should not do itself.

/// Build and run the application, blocking until its last window closes.
///
/// # Panics
/// Panics if the webview runtime cannot start, which leaves nothing to show an
/// error in.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("failed to start the Plaza Desktop window");
}

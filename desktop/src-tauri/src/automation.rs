//! A scripting hook for development builds.
//!
//! When `PLAZA_DESKTOP_EVAL` names a JavaScript file, a debug build evaluates it in
//! the main webview once the page has loaded. That is enough to open windows and
//! click through the UI unattended, which is how the documentation screenshots and
//! the manual smoke checks are driven. Release builds do not contain this module.

use tauri::webview::PageLoadEvent;
use tauri::{Runtime, Webview};

/// The environment variable naming the script to run.
pub const SCRIPT_ENV: &str = "PLAZA_DESKTOP_EVAL";

/// Evaluate the configured script, if any, when `webview` finishes loading.
pub fn on_page_load<R: Runtime>(webview: &Webview<R>, event: PageLoadEvent) {
    if event != PageLoadEvent::Finished {
        return;
    }
    let Some(path) = std::env::var_os(SCRIPT_ENV) else {
        return;
    };
    match std::fs::read_to_string(&path) {
        Ok(script) => {
            if let Err(e) = webview.eval(script) {
                tracing::warn!("could not evaluate {}: {e}", path.to_string_lossy());
            }
        }
        Err(e) => tracing::warn!("could not read {}: {e}", path.to_string_lossy()),
    }
}

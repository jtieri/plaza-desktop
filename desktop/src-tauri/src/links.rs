//! Where links are allowed to lead.
//!
//! The webview shows the bundled UI and nothing else. A link to anywhere else is
//! handed to the system's browser or mail client, and the webview itself is kept
//! from navigating away, so remote pages never run with access to the app's
//! commands.

use reqwest::Url;

/// Schemes worth handing to the system. Anything else, `file:` and `javascript:`
/// included, has no business coming from a link in the UI.
const EXTERNAL_SCHEMES: [&str; 3] = ["https", "http", "mailto"];

/// Check that `raw` is a link the system should open, and normalise it.
///
/// # Errors
/// Returns a message for the UI if it is not a URL or uses another scheme.
pub fn validate_external(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|e| format!("not a link: {e}"))?;
    if !EXTERNAL_SCHEMES.contains(&url.scheme()) {
        return Err(format!("{} links are not opened", url.scheme()));
    }
    if url.scheme() != "mailto" && url.host_str().is_none_or(str::is_empty) {
        return Err("the link has no host".to_owned());
    }
    Ok(url)
}

/// Open `raw` with the system's handler for it, without waiting on that program.
///
/// # Errors
/// Returns a message for the UI if the link is refused or nothing could open it.
pub fn open_external(raw: &str) -> Result<(), String> {
    let url = validate_external(raw)?;
    open::that_detached(url.as_str()).map_err(|e| format!("could not open the link: {e}"))
}

/// Whether the webview may navigate to `url`: only the bundled UI's own origin,
/// which differs by platform, and the dev server in development builds.
pub fn is_app_url(url: &Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost")) => true,
        ("about", _) => url.path() == "blank",
        ("http", Some("localhost")) => cfg!(debug_assertions) && url.port() == Some(DEV_PORT),
        _ => false,
    }
}

/// The Vite dev server's port, as set in `vite.config.ts` and `tauri.conf.json`.
const DEV_PORT: u16 = 1420;

#[cfg(test)]
mod tests {
    use super::*;

    fn url(raw: &str) -> Url {
        Url::parse(raw).unwrap()
    }

    #[test]
    fn web_and_mail_links_are_external() {
        for link in [
            "https://plaza.one/lastfm",
            "http://radio.plaza.one/mp3",
            "mailto:mail@plaza.one",
            "https://www.patreon.com/nightwaveplaza?x=1#top",
        ] {
            assert_eq!(
                validate_external(link).unwrap().as_str(),
                url(link).as_str()
            );
        }
    }

    #[test]
    fn other_schemes_are_refused() {
        for link in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "tauri://localhost/index.html",
            "smb://server/share",
            "ftp://example.com/file",
            "vbscript:msgbox(1)",
        ] {
            assert!(validate_external(link).is_err(), "{link} was accepted");
        }
    }

    #[test]
    fn things_that_are_not_links_are_refused() {
        for link in [
            "",
            "   ",
            "plaza.one",
            "/etc/passwd",
            "C:\\Windows",
            "https://",
            "-flag",
        ] {
            assert!(validate_external(link).is_err(), "{link:?} was accepted");
        }
    }

    #[test]
    fn the_bundled_ui_may_be_navigated_to() {
        assert!(is_app_url(&url("tauri://localhost")));
        assert!(is_app_url(&url("tauri://localhost/index.html#x")));
        assert!(is_app_url(&url("http://tauri.localhost/")));
        assert!(is_app_url(&url("https://tauri.localhost/assets/app.js")));
        assert!(is_app_url(&url("about:blank")));
    }

    #[test]
    fn everything_else_is_kept_out_of_the_webview() {
        for link in [
            "https://plaza.one/",
            "https://api.plaza.one/v2/status",
            "tauri://example.com/",
            "https://tauri.localhost.example.com/",
            "http://localhost/",
            "http://localhost:8080/",
            "http://127.0.0.1:1420/",
            "file:///etc/passwd",
            "about:srcdoc",
            "data:text/html,hi",
        ] {
            assert!(!is_app_url(&url(link)), "{link} was allowed");
        }
    }

    #[test]
    fn the_dev_server_is_only_trusted_in_development_builds() {
        assert_eq!(
            is_app_url(&url("http://localhost:1420/")),
            cfg!(debug_assertions)
        );
    }
}

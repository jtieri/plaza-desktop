//! Real-time updates over Plaza's WebSocket feed.
//!
//! Plaza broadcasts through a Laravel Reverb server, which speaks the Pusher
//! Channels protocol: JSON text frames of the shape
//! `{"event": ..., "channel": ..., "data": "<JSON-encoded string>"}`. The public
//! `status` channel carries three events — `status`, `listeners`, and `reactions`.
//!
//! [`SocketClient::connect`] spawns a background task that maintains the connection
//! (reconnecting with exponential backoff) and broadcasts [`SocketEvent`]s to any
//! number of subscribers.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::Message;

use crate::models::StatusResource;

/// The Reverb endpoint. The path segment after `/app/` is Plaza's public
/// application key, the same one the web client ships with.
const FEED_URL: &str = "wss://ws.plaza.one/app/9ae851ff85155048e0b33b7244136f2a?protocol=7";

/// The public channel carrying now-playing updates.
const CHANNEL: &str = "status";

/// Used until the server announces its own `activity_timeout`.
const DEFAULT_ACTIVITY_TIMEOUT: Duration = Duration::from_secs(30);

/// Longest pause between reconnection attempts.
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// A real-time update from the Plaza broadcast.
//
// `Status` is far larger than the other variants, but it's also by far the most
// common, so the unused padding clippy warns about is rarely actually unused.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum SocketEvent {
    /// The now-playing song and its metadata changed.
    Status(StatusResource),
    /// The live listener count changed.
    Listeners(u32),
    /// The reaction total for the current song changed.
    Reactions(u32),
    /// The connection dropped.
    Disconnected,
    /// The connection was (re-)established.
    Reconnected,
}

/// A handle to the real-time event broadcast.
pub struct SocketClient {
    sender: broadcast::Sender<SocketEvent>,
}

impl SocketClient {
    /// Connect and start the background task that maintains the connection and
    /// broadcasts [`SocketEvent`]s.
    ///
    /// # Errors
    /// Currently infallible — the task connects and reconnects in the background —
    /// but returns [`Result`](crate::Result) to allow for eager-connect failures later.
    pub async fn connect() -> crate::error::Result<Self> {
        let (sender, _) = broadcast::channel::<SocketEvent>(64);
        tokio::spawn(run(sender.clone()));
        Ok(SocketClient { sender })
    }

    /// Subscribe to the broadcast of real-time events. Each subscriber receives
    /// every event sent after it subscribes.
    pub fn subscribe(&self) -> broadcast::Receiver<SocketEvent> {
        self.sender.subscribe()
    }
}

/// Keep a session alive forever, backing off between failed attempts.
async fn run(sender: broadcast::Sender<SocketEvent>) {
    let mut backoff = Duration::from_secs(1);
    loop {
        tracing::info!("Connecting to the Plaza real-time feed...");
        let mut subscribed = false;
        let reason = session(&sender, &mut subscribed).await;
        tracing::warn!("Real-time feed disconnected: {reason}");
        let _ = sender.send(SocketEvent::Disconnected);

        // A session that got as far as subscribing was healthy; retry promptly.
        if subscribed {
            backoff = Duration::from_secs(1);
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(MAX_BACKOFF);
    }
}

/// Run one connection until it ends, returning why. Sets `subscribed` once the
/// channel subscription is confirmed.
async fn session(sender: &broadcast::Sender<SocketEvent>, subscribed: &mut bool) -> String {
    let mut ws = match tokio_tungstenite::connect_async(FEED_URL).await {
        Ok((ws, _response)) => ws,
        Err(e) => return format!("connect failed: {e}"),
    };

    let mut activity_timeout = DEFAULT_ACTIVITY_TIMEOUT;
    // True after we ping an idle connection and before anything comes back.
    let mut awaiting_pong = false;

    loop {
        let message = match tokio::time::timeout(activity_timeout, ws.next()).await {
            Ok(Some(Ok(message))) => message,
            Ok(Some(Err(e))) => return format!("read failed: {e}"),
            Ok(None) => return "closed by server".to_owned(),
            Err(_idle) => {
                if awaiting_pong {
                    return "no response to ping".to_owned();
                }
                if let Err(e) = send_json(&mut ws, r#"{"event":"pusher:ping","data":{}}"#).await {
                    return format!("ping failed: {e}");
                }
                awaiting_pong = true;
                continue;
            }
        };
        awaiting_pong = false;

        let text = match message {
            Message::Text(text) => text,
            Message::Close(_) => return "closed by server".to_owned(),
            // tungstenite answers WebSocket-level pings itself.
            _ => continue,
        };

        match parse_frame(text.as_str()) {
            Frame::Established {
                activity_timeout: t,
            } => {
                if let Some(secs) = t {
                    activity_timeout = Duration::from_secs(secs.max(1));
                }
                let subscribe =
                    format!(r#"{{"event":"pusher:subscribe","data":{{"channel":"{CHANNEL}"}}}}"#);
                if let Err(e) = send_json(&mut ws, &subscribe).await {
                    return format!("subscribe failed: {e}");
                }
            }
            Frame::Subscribed => {
                tracing::info!("Real-time feed connected");
                *subscribed = true;
                let _ = sender.send(SocketEvent::Reconnected);
            }
            Frame::Ping => {
                if let Err(e) = send_json(&mut ws, r#"{"event":"pusher:pong","data":{}}"#).await {
                    return format!("pong failed: {e}");
                }
            }
            Frame::Event(event) => {
                let _ = sender.send(event);
            }
            Frame::Error(message) => return format!("server error: {message}"),
            Frame::Ignored => {}
        }
    }
}

async fn send_json<S>(ws: &mut S, json: &str) -> Result<(), S::Error>
where
    S: SinkExt<Message> + Unpin,
{
    ws.send(Message::text(json)).await
}

/// What one incoming text frame means to the session loop.
//
// Short-lived and matched immediately, so boxing the large variant buys nothing.
#[allow(clippy::large_enum_variant)]
#[derive(Debug)]
enum Frame {
    /// The handshake completed; the server may dictate the idle timeout (seconds).
    Established { activity_timeout: Option<u64> },
    /// Our channel subscription was accepted.
    Subscribed,
    /// The server wants a `pusher:pong`.
    Ping,
    /// A broadcast worth forwarding to subscribers.
    Event(SocketEvent),
    /// The server reported a protocol error.
    Error(String),
    /// Anything else: pongs, unknown events, malformed frames.
    Ignored,
}

#[derive(Deserialize)]
struct Envelope {
    event: String,
    #[serde(default)]
    data: serde_json::Value,
}

/// Decode a Pusher-protocol text frame.
fn parse_frame(text: &str) -> Frame {
    let Ok(envelope) = serde_json::from_str::<Envelope>(text) else {
        tracing::warn!("Unparseable real-time frame");
        return Frame::Ignored;
    };
    // `data` is normally a JSON document encoded as a string, but the protocol
    // also permits a plain object.
    let data = match envelope.data {
        serde_json::Value::String(inner) => {
            serde_json::from_str(&inner).unwrap_or(serde_json::Value::Null)
        }
        other => other,
    };

    match envelope.event.as_str() {
        "pusher:connection_established" => Frame::Established {
            activity_timeout: data
                .get("activity_timeout")
                .and_then(serde_json::Value::as_u64),
        },
        "pusher_internal:subscription_succeeded" => Frame::Subscribed,
        "pusher:ping" => Frame::Ping,
        "pusher:error" => Frame::Error(
            data.get("message")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unknown")
                .to_owned(),
        ),
        "status" => match serde_json::from_value::<StatusResource>(data) {
            Ok(status) => Frame::Event(SocketEvent::Status(status)),
            Err(e) => {
                tracing::warn!("Failed to parse status event: {e}");
                Frame::Ignored
            }
        },
        "listeners" => count(&data, "listeners")
            .map_or(Frame::Ignored, |n| Frame::Event(SocketEvent::Listeners(n))),
        "reactions" => count(&data, "reactions")
            .map_or(Frame::Ignored, |n| Frame::Event(SocketEvent::Reactions(n))),
        _ => Frame::Ignored,
    }
}

fn count(data: &serde_json::Value, key: &str) -> Option<u32> {
    data.get(key)?.as_u64().and_then(|n| u32::try_from(n).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Frames below were captured from the live feed.

    #[test]
    fn handshake_reports_activity_timeout() {
        let frame = parse_frame(
            r#"{"event":"pusher:connection_established","data":"{\"socket_id\":\"272630671.191979148\",\"activity_timeout\":30}"}"#,
        );
        assert!(matches!(
            frame,
            Frame::Established {
                activity_timeout: Some(30)
            }
        ));
    }

    #[test]
    fn subscription_success_is_recognised() {
        let frame = parse_frame(
            r#"{"event":"pusher_internal:subscription_succeeded","data":"{}","channel":"status"}"#,
        );
        assert!(matches!(frame, Frame::Subscribed));
    }

    #[test]
    fn status_event_carries_the_song() {
        let frame = parse_frame(
            r#"{"event":"status","channel":"status","data":"{\"song\":{\"id\":\"ee03ac77165a3d7148941c19\",\"artist\":\"V\\u0394C\\u0394NT\",\"album\":\"Album\",\"title\":\"Title\",\"length\":277,\"artwork_src\":\"https:\\/\\/media.plaza.one\\/covers\\/e1fdd7d31b190ce5.jpg\",\"artwork_sm_src\":\"https:\\/\\/media.plaza.one\\/covers\\/e1fdd7d31b190ce5.sm.jpg\",\"preview_src\":\"https:\\/\\/media.plaza.one\\/previews\\/14761806c00b6e16.mp3\"},\"listeners\":176,\"reactions\":0,\"position\":35,\"updated_at\":1798270992}"}"#,
        );
        let Frame::Event(SocketEvent::Status(status)) = frame else {
            panic!("expected a status event, got {frame:?}");
        };
        assert_eq!(status.song.title, "Title");
        assert_eq!(status.listeners, 176);
    }

    #[test]
    fn listener_and_reaction_counts_are_extracted() {
        let listeners =
            parse_frame(r#"{"event":"listeners","data":"{\"listeners\":174}","channel":"status"}"#);
        assert!(matches!(
            listeners,
            Frame::Event(SocketEvent::Listeners(174))
        ));

        let reactions =
            parse_frame(r#"{"event":"reactions","data":"{\"reactions\":7}","channel":"status"}"#);
        assert!(matches!(reactions, Frame::Event(SocketEvent::Reactions(7))));
    }

    #[test]
    fn server_ping_and_errors_are_surfaced() {
        assert!(matches!(
            parse_frame(r#"{"event":"pusher:ping","data":{}}"#),
            Frame::Ping
        ));
        let error =
            parse_frame(r#"{"event":"pusher:error","data":{"code":4001,"message":"nope"}}"#);
        assert!(matches!(error, Frame::Error(m) if m == "nope"));
    }

    #[test]
    fn junk_is_ignored() {
        assert!(matches!(parse_frame("not json"), Frame::Ignored));
        assert!(matches!(
            parse_frame(r#"{"event":"pusher:pong","data":"{}"}"#),
            Frame::Ignored
        ));
        assert!(matches!(
            parse_frame(r#"{"event":"listeners","data":"{\"listeners\":\"many\"}"}"#),
            Frame::Ignored
        ));
    }

    /// Live-network check, skipped by default: `cargo test -p plaza-api -- --ignored`.
    #[tokio::test]
    #[ignore = "requires network access to ws.plaza.one"]
    async fn live_feed_delivers_a_status() {
        let client = SocketClient::connect().await.unwrap();
        let mut rx = client.subscribe();
        let status = tokio::time::timeout(Duration::from_secs(20), async {
            loop {
                if let Ok(SocketEvent::Status(status)) = rx.recv().await {
                    break status;
                }
            }
        })
        .await
        .expect("no status within 20s");
        assert!(!status.song.title.is_empty());
    }
}

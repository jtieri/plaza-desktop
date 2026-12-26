//! The bridge between the webview and Plaza's REST API.
//!
//! The webview cannot call `api.plaza.one` itself: the API does not answer CORS
//! preflights from an app origin. So the UI hands each request to [`ApiBridge`],
//! which performs it with `reqwest` and hands back the status and body for the UI's
//! own error handling to interpret.
//!
//! The bridge is deliberately narrow. It only talks to one base URL, only to paths
//! under `v2/`, and it is the only place the bearer token is ever attached, so a
//! misbehaving page cannot use it as a general-purpose HTTP client or read the
//! token back out.

use std::time::Duration;

use reqwest::{Method, Url};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::session::Session;

/// Where the API lives in production.
pub const PLAZA_API_URL: &str = "https://api.plaza.one";

/// Issues a bearer token in exchange for credentials.
const TOKEN_ENDPOINT: &str = "v2/auth/token";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

/// The HTTP methods the UI uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum ApiMethod {
    /// `GET`
    Get,
    /// `POST`
    Post,
    /// `PUT`
    Put,
    /// `DELETE`
    Delete,
}

impl From<ApiMethod> for Method {
    fn from(method: ApiMethod) -> Self {
        match method {
            ApiMethod::Get => Method::GET,
            ApiMethod::Post => Method::POST,
            ApiMethod::Put => Method::PUT,
            ApiMethod::Delete => Method::DELETE,
        }
    }
}

/// One API call, as the UI describes it.
#[derive(Debug, Clone, Deserialize)]
pub struct ApiRequest {
    /// The HTTP method.
    pub method: ApiMethod,
    /// A path relative to the API root, such as `v2/history`.
    pub path: String,
    /// Query parameters, already flattened to strings.
    #[serde(default)]
    pub query: Vec<(String, String)>,
    /// A JSON body, if the call has one.
    #[serde(default)]
    pub body: Option<Value>,
}

/// What the server said. Any status is a successful bridge call: deciding that a
/// 422 is an error is the UI's job, and it needs the body to do it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ApiResponse {
    /// The HTTP status code.
    pub status: u16,
    /// The decoded JSON body; a JSON string holding the raw text when the body is
    /// not JSON; `null` when it is empty.
    pub body: Value,
}

/// Why a request never produced a response.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, Serialize)]
#[serde(tag = "kind", content = "message", rename_all = "snake_case")]
pub enum BridgeError {
    /// The path is not one the bridge will forward.
    #[error("refusing to request `{0}`")]
    InvalidPath(String),
    /// The server did not answer in time.
    #[error("the request timed out")]
    Timeout,
    /// The request failed before a response arrived.
    #[error("network error: {0}")]
    Network(String),
}

impl From<reqwest::Error> for BridgeError {
    fn from(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Timeout
        } else {
            // Drop the URL: it adds nothing the UI can show and may carry a query.
            Self::Network(error.without_url().to_string())
        }
    }
}

/// Performs API requests on the UI's behalf.
pub struct ApiBridge {
    http: reqwest::Client,
    base: Url,
    session: Session,
}

impl ApiBridge {
    /// A bridge to `base`, authenticating with `session`.
    ///
    /// # Errors
    /// Fails if the HTTP client cannot be built, which means the TLS backend could
    /// not initialise.
    pub fn new(base: Url, session: Session) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .user_agent(concat!("plaza-desktop/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()?;
        Ok(Self {
            http,
            base,
            session,
        })
    }

    /// The session this bridge authenticates with.
    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Forward `request` to the API.
    ///
    /// A successful sign-in is handled here rather than in the UI: the issued token
    /// is adopted by the session and blanked out of the body before it is returned.
    ///
    /// # Errors
    /// [`BridgeError::InvalidPath`] if the path is outside the API, and
    /// [`BridgeError::Timeout`] or [`BridgeError::Network`] if no response arrived.
    /// A response with an error status is not an error here.
    pub async fn request(&self, request: ApiRequest) -> Result<ApiResponse, BridgeError> {
        let path = normalize_path(&request.path)?;
        let url = self
            .base
            .join(path)
            .map_err(|_| BridgeError::InvalidPath(request.path.clone()))?;

        let mut call = self.http.request(request.method.into(), url);
        if !request.query.is_empty() {
            call = call.query(&request.query);
        }
        if let Some(body) = &request.body {
            call = call.json(body);
        }
        if let Some(token) = self.session.token() {
            call = call.bearer_auth(token);
        }

        let response = call
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await?;
        let status = response.status();
        let mut body = decode_body(&response.text().await?);

        if status.is_success() && request.method == ApiMethod::Post && path == TOKEN_ENDPOINT {
            if let Some(token) = take_token(&mut body) {
                self.session.sign_in(token).await;
            }
        }

        Ok(ApiResponse {
            status: status.as_u16(),
            body,
        })
    }
}

/// Reduce a UI-supplied path to the form joined onto the base URL, or refuse it.
///
/// Accepted: `v2/...` with an optional leading slash, made of plain path characters.
/// Anything that could leave the API root (a scheme, `..`, `//`, a query or
/// fragment smuggled into the path) is rejected.
fn normalize_path(path: &str) -> Result<&str, BridgeError> {
    let refuse = || BridgeError::InvalidPath(path.to_owned());
    let trimmed = path.strip_prefix('/').unwrap_or(path);

    let plain = trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.'));
    let rooted = trimmed.starts_with("v2/") && trimmed.len() > "v2/".len();
    let contained = trimmed
        .split('/')
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..");

    // A trailing slash yields one empty segment, which `contained` also rejects.
    if plain && rooted && contained {
        Ok(trimmed)
    } else {
        Err(refuse())
    }
}

fn decode_body(text: &str) -> Value {
    if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned()))
    }
}

/// Remove the bearer token from a sign-in response, leaving `null` in its place.
fn take_token(body: &mut Value) -> Option<String> {
    let slot = body.get_mut("token")?;
    match slot.take() {
        Value::String(token) if !token.is_empty() => Some(token),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use wiremock::matchers::{body_json, header, method, path, query_param};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;
    use crate::session::testing::MemoryStore;

    fn bridge(server_uri: &str, store: MemoryStore) -> ApiBridge {
        ApiBridge::new(Url::parse(server_uri).unwrap(), Session::restore(store)).unwrap()
    }

    fn get(path: &str) -> ApiRequest {
        ApiRequest {
            method: ApiMethod::Get,
            path: path.to_owned(),
            query: Vec::new(),
            body: None,
        }
    }

    fn post(path: &str, body: Value) -> ApiRequest {
        ApiRequest {
            method: ApiMethod::Post,
            path: path.to_owned(),
            query: Vec::new(),
            body: Some(body),
        }
    }

    #[test]
    fn accepts_api_paths_with_or_without_a_leading_slash() {
        assert_eq!(normalize_path("v2/history"), Ok("v2/history"));
        assert_eq!(
            normalize_path("/v2/users/me/favorites"),
            Ok("v2/users/me/favorites")
        );
        assert_eq!(
            normalize_path("v2/songs/672f387bc4959f76cddb544e"),
            Ok("v2/songs/672f387bc4959f76cddb544e")
        );
    }

    #[test]
    fn refuses_anything_outside_the_api() {
        for path in [
            "",
            "/",
            "v2",
            "v2/",
            "status",
            "/auth/csrf-cookie",
            "v2/../admin",
            "v2/./history",
            "v2//history",
            "v2/history/",
            "//evil.example/v2/history",
            "https://evil.example/v2/history",
            "v2/history?page=2",
            "v2/history#frag",
            "v2/hist ory",
            "v2/%2e%2e/admin",
            "v2\\history",
        ] {
            assert_eq!(
                normalize_path(path),
                Err(BridgeError::InvalidPath(path.to_owned())),
                "{path:?} should be refused"
            );
        }
    }

    #[test]
    fn request_descriptions_deserialize_from_the_ui_shape() {
        let request: ApiRequest = serde_json::from_value(json!({
            "method": "PUT",
            "path": "v2/users/me",
            "query": [["page", "2"]],
            "body": { "email": "a@b.c" }
        }))
        .unwrap();
        assert_eq!(request.method, ApiMethod::Put);
        assert_eq!(request.query, vec![("page".to_owned(), "2".to_owned())]);

        let bare: ApiRequest =
            serde_json::from_value(json!({ "method": "GET", "path": "v2/news" })).unwrap();
        assert!(bare.query.is_empty() && bare.body.is_none());

        assert!(serde_json::from_value::<ApiRequest>(
            json!({ "method": "PATCH", "path": "v2/news" })
        )
        .is_err());
    }

    #[test]
    fn errors_serialize_as_a_tagged_kind() {
        assert_eq!(
            serde_json::to_value(BridgeError::Timeout).unwrap(),
            json!({ "kind": "timeout" })
        );
        assert_eq!(
            serde_json::to_value(BridgeError::Network("refused".into())).unwrap(),
            json!({ "kind": "network", "message": "refused" })
        );
    }

    #[tokio::test]
    async fn forwards_query_and_decodes_json() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/history"))
            .and(query_param("page", "2"))
            .and(header("accept", "application/json"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": [1, 2] })))
            .expect(1)
            .mount(&server)
            .await;

        let mut request = get("v2/history");
        request.query = vec![("page".to_owned(), "2".to_owned())];
        let response = bridge(&server.uri(), MemoryStore::default())
            .request(request)
            .await
            .unwrap();

        assert_eq!(response.status, 200);
        assert_eq!(response.body, json!({ "data": [1, 2] }));
    }

    #[tokio::test]
    async fn sends_no_authorization_when_signed_out() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/news"))
            .respond_with(ResponseTemplate::new(200))
            .mount(&server)
            .await;

        bridge(&server.uri(), MemoryStore::default())
            .request(get("v2/news"))
            .await
            .unwrap();

        let received = &server.received_requests().await.unwrap()[0];
        assert!(!received.headers.contains_key("authorization"));
    }

    #[tokio::test]
    async fn attaches_the_bearer_token_when_signed_in() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/users/me"))
            .and(header("authorization", "Bearer saved-token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "data": {} })))
            .expect(1)
            .mount(&server)
            .await;

        let response = bridge(&server.uri(), MemoryStore::holding("saved-token"))
            .request(get("v2/users/me"))
            .await
            .unwrap();
        assert_eq!(response.status, 200);
    }

    #[tokio::test]
    async fn signing_in_keeps_the_token_and_hides_it_from_the_ui() {
        let server = MockServer::start().await;
        let form = json!({ "username": "u", "password": "p", "remember": true });
        Mock::given(method("POST"))
            .and(path("/v2/auth/token"))
            .and(body_json(&form))
            .respond_with(
                ResponseTemplate::new(200)
                    .set_body_json(json!({ "data": { "username": "u" }, "token": "issued" })),
            )
            .mount(&server)
            .await;

        let store = MemoryStore::default();
        let bridge = bridge(&server.uri(), store.clone());
        let response = bridge.request(post("v2/auth/token", form)).await.unwrap();

        assert_eq!(
            response.body,
            json!({ "data": { "username": "u" }, "token": null })
        );
        assert_eq!(bridge.session().token().as_deref(), Some("issued"));
        assert_eq!(store.saved().as_deref(), Some("issued"));
    }

    #[tokio::test]
    async fn a_rejected_sign_in_changes_nothing_and_passes_the_errors_through() {
        let server = MockServer::start().await;
        let errors = json!({ "key": "errors.fields.password_required", "token": "decoy" });
        Mock::given(method("POST"))
            .and(path("/v2/auth/token"))
            .respond_with(ResponseTemplate::new(422).set_body_json(&errors))
            .mount(&server)
            .await;

        let store = MemoryStore::default();
        let bridge = bridge(&server.uri(), store.clone());
        let response = bridge
            .request(post("v2/auth/token", json!({})))
            .await
            .unwrap();

        assert_eq!(response.status, 422);
        assert_eq!(response.body, errors);
        assert!(!bridge.session().is_signed_in());
        assert_eq!(store.saved(), None);
    }

    #[tokio::test]
    async fn a_token_field_elsewhere_is_left_alone() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/v2/news"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({ "token": "nope" })))
            .mount(&server)
            .await;

        let bridge = bridge(&server.uri(), MemoryStore::default());
        let response = bridge.request(get("v2/news")).await.unwrap();

        assert_eq!(response.body, json!({ "token": "nope" }));
        assert!(!bridge.session().is_signed_in());
    }

    #[tokio::test]
    async fn error_statuses_are_responses_not_errors() {
        let server = MockServer::start().await;
        for (route, status) in [
            ("/v2/a", 401),
            ("/v2/b", 404),
            ("/v2/c", 429),
            ("/v2/d", 500),
        ] {
            Mock::given(path(route))
                .respond_with(ResponseTemplate::new(status))
                .mount(&server)
                .await;
        }

        let bridge = bridge(&server.uri(), MemoryStore::default());
        for (route, status) in [("v2/a", 401), ("v2/b", 404), ("v2/c", 429), ("v2/d", 500)] {
            let response = bridge.request(get(route)).await.unwrap();
            assert_eq!(response.status, status);
            assert_eq!(response.body, Value::Null);
        }
    }

    #[tokio::test]
    async fn a_body_that_is_not_json_comes_back_as_text() {
        let server = MockServer::start().await;
        Mock::given(path("/v2/news"))
            .respond_with(ResponseTemplate::new(502).set_body_string("<html>Bad Gateway</html>"))
            .mount(&server)
            .await;

        let response = bridge(&server.uri(), MemoryStore::default())
            .request(get("v2/news"))
            .await
            .unwrap();
        assert_eq!(response.status, 502);
        assert_eq!(response.body, json!("<html>Bad Gateway</html>"));
    }

    #[tokio::test]
    async fn an_invalid_path_never_reaches_the_network() {
        let server = MockServer::start().await;
        let error = bridge(&server.uri(), MemoryStore::holding("secret"))
            .request(get("https://evil.example/v2/x"))
            .await
            .unwrap_err();

        assert!(matches!(error, BridgeError::InvalidPath(_)));
        assert!(server.received_requests().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_unreachable_server_is_a_network_error() {
        // Bind and drop a listener to get a port that refuses connections.
        let port = {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let error = bridge(&format!("http://127.0.0.1:{port}"), MemoryStore::default())
            .request(get("v2/news"))
            .await
            .unwrap_err();

        assert!(matches!(error, BridgeError::Network(_)), "{error:?}");
    }
}

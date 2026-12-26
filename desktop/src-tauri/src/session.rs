//! The signed-in session: one bearer token, kept in memory and mirrored to a store.
//!
//! The token never crosses into the webview. The UI asks whether a session exists
//! and asks for it to be cleared; attaching the token to requests happens on this
//! side, in [`crate::api`].

use std::sync::{Arc, PoisonError, RwLock};

/// Somewhere a token survives between runs.
///
/// Implementations may block (the keyring talks to D-Bus on Linux), so [`Session`]
/// only calls them from blocking-friendly contexts.
pub trait TokenStore: Send + Sync + 'static {
    /// The saved token, if there is one.
    fn load(&self) -> Option<String>;
    /// Persist `token`, replacing any previous one.
    fn save(&self, token: &str);
    /// Forget the saved token. A no-op when nothing is saved.
    fn delete(&self);
}

/// The OS keyring, with `plaza-api`'s file fallback behind it.
///
/// This is the same entry the TUI uses, so signing in to either client signs in
/// to both.
#[derive(Debug, Default, Clone, Copy)]
pub struct KeyringStore;

impl TokenStore for KeyringStore {
    fn load(&self) -> Option<String> {
        plaza_api::auth::load_token()
    }

    fn save(&self, token: &str) {
        plaza_api::auth::save_token(token);
    }

    fn delete(&self) {
        plaza_api::auth::delete_token();
    }
}

/// The current session, shared between commands.
pub struct Session {
    store: Arc<dyn TokenStore>,
    token: RwLock<Option<String>>,
}

impl Session {
    /// Start from whatever the store has saved. Blocks on the store.
    pub fn restore(store: impl TokenStore) -> Self {
        let token = store.load().filter(|token| !token.is_empty());
        Self {
            store: Arc::new(store),
            token: RwLock::new(token),
        }
    }

    /// The bearer token to send with requests, if signed in.
    pub fn token(&self) -> Option<String> {
        // A poisoned lock still holds a valid Option; there is no invariant to lose.
        self.token
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether a token is held.
    pub fn is_signed_in(&self) -> bool {
        self.token().is_some()
    }

    /// Adopt a freshly issued token and persist it.
    pub async fn sign_in(&self, token: String) {
        self.replace(Some(token.clone()));
        let store = Arc::clone(&self.store);
        self.on_store(move || store.save(&token)).await;
    }

    /// Drop the token here and in the store.
    pub async fn sign_out(&self) {
        if self.replace(None).is_none() {
            return;
        }
        let store = Arc::clone(&self.store);
        self.on_store(move || store.delete()).await;
    }

    fn replace(&self, token: Option<String>) -> Option<String> {
        std::mem::replace(
            &mut *self.token.write().unwrap_or_else(PoisonError::into_inner),
            token,
        )
    }

    /// Run store I/O off the async executor. A store that panics loses its write,
    /// not the session: the in-memory token has already been updated.
    async fn on_store(&self, work: impl FnOnce() + Send + 'static) {
        if let Err(e) = tokio::task::spawn_blocking(work).await {
            tracing::warn!("token store task failed: {e}");
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    use std::sync::{Arc, Mutex};

    use super::TokenStore;

    /// A store that lives in memory and can be inspected after the fact.
    #[derive(Default, Clone)]
    pub struct MemoryStore(Arc<Mutex<Option<String>>>);

    impl MemoryStore {
        pub fn holding(token: &str) -> Self {
            Self(Arc::new(Mutex::new(Some(token.to_owned()))))
        }

        pub fn saved(&self) -> Option<String> {
            self.0.lock().unwrap().clone()
        }
    }

    impl TokenStore for MemoryStore {
        fn load(&self) -> Option<String> {
            self.saved()
        }

        fn save(&self, token: &str) {
            *self.0.lock().unwrap() = Some(token.to_owned());
        }

        fn delete(&self) {
            *self.0.lock().unwrap() = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::MemoryStore;
    use super::*;

    #[test]
    fn restores_a_saved_token() {
        let session = Session::restore(MemoryStore::holding("abc"));
        assert_eq!(session.token().as_deref(), Some("abc"));
        assert!(session.is_signed_in());
    }

    #[test]
    fn an_empty_saved_token_is_no_session() {
        let session = Session::restore(MemoryStore::holding(""));
        assert!(!session.is_signed_in());
    }

    #[tokio::test]
    async fn signing_in_persists_and_signing_out_forgets() {
        let store = MemoryStore::default();
        let session = Session::restore(store.clone());
        assert!(!session.is_signed_in());

        session.sign_in("fresh".to_owned()).await;
        assert_eq!(session.token().as_deref(), Some("fresh"));
        assert_eq!(store.saved().as_deref(), Some("fresh"));

        session.sign_out().await;
        assert!(!session.is_signed_in());
        assert_eq!(store.saved(), None);
    }

    #[tokio::test]
    async fn signing_out_twice_is_harmless() {
        let session = Session::restore(MemoryStore::default());
        session.sign_out().await;
        session.sign_out().await;
        assert!(!session.is_signed_in());
    }
}

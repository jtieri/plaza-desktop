//! The commands the webview can invoke.

use tauri::State;

use crate::api::{ApiBridge, ApiRequest, ApiResponse, BridgeError};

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

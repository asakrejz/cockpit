//! OpenProject: the connection test (`/api/openproject/check`).

use cockpit_core::api::OpenProjectCheck;
use feature_ui::t;
use gloo_net::http::Request;

use super::{CallError, rejection};

/// Connection test for OpenProject (`POST /api/openproject/check`). Read only; the answer never
/// contains the key.
pub async fn post_openproject_check() -> Result<OpenProjectCheck, CallError> {
    let request = Request::post("/api/openproject/check")
        .header("Content-Type", "application/json")
        .build()
        .map_err(|_| CallError::Rejected(t!(ServerTestNotStarted)))?;
    let resp = request.send().await.map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<OpenProjectCheck>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

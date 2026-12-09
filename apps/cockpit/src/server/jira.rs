//! Jira: the connection test (`/api/jira/check`).

use cockpit_core::api::JiraCheck;
use feature_ui::t;
use gloo_net::http::Request;

use super::{CallError, rejection};

/// Connection test for Jira via API token (`POST /api/jira/check`). Read only; the answer
/// never contains the token.
pub async fn post_jira_check() -> Result<JiraCheck, CallError> {
    let request = Request::post("/api/jira/check")
        .header("Content-Type", "application/json")
        .build()
        .map_err(|_| CallError::Rejected(t!(ServerTestNotStarted)))?;
    let resp = request.send().await.map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<JiraCheck>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

//! Jira: projects, assignable people, sprints, issue types and the connection test (`/api/jira/…`).

use cockpit_core::api::{
    AssignableResponse, JiraCheck, JiraCreateFieldsResponse, JiraIssueTypesResponse,
    JiraProjectsResponse, JiraSprintsResponse,
};
use feature_ui::t;
use gloo_net::http::Request;

use super::{CallError, rejection};

/// The Jira projects for the selection in the inbox (`GET /api/jira/projects`).
pub async fn fetch_jira_projects() -> Result<JiraProjectsResponse, CallError> {
    let resp = Request::get("/api/jira/projects")
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<JiraProjectsResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

/// People Jira lets you assign tickets of `project` to, matching `query`
/// (`GET /api/jira/assignable`, read only).
pub async fn fetch_jira_assignable(
    project: &str,
    query: &str,
) -> Result<AssignableResponse, CallError> {
    let resp = Request::get("/api/jira/assignable")
        .query([("project", project), ("query", query)])
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<AssignableResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

/// The open sprints a ticket of `project` can move to (`GET /api/jira/sprints`, read only).
pub async fn fetch_jira_sprints(project: &str) -> Result<JiraSprintsResponse, CallError> {
    let resp = Request::get("/api/jira/sprints")
        .query([("project", project)])
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<JiraSprintsResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

/// The issue types a new ticket of `project` can have (`GET /api/jira/issue-types`, read only).
pub async fn fetch_jira_issue_types(project: &str) -> Result<JiraIssueTypesResponse, CallError> {
    let resp = Request::get("/api/jira/issue-types")
        .query([("project", project)])
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<JiraIssueTypesResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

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

/// The fields a new ticket of `project` with the issue type `issue_type` (its ID) needs beyond
/// the usual ones (`GET /api/jira/create-fields`, read only).
pub async fn fetch_jira_create_fields(
    project: &str,
    issue_type: &str,
) -> Result<JiraCreateFieldsResponse, CallError> {
    let resp = Request::get("/api/jira/create-fields")
        .query([("project", project), ("issue_type", issue_type)])
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<JiraCreateFieldsResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

//! The lookups of the active ticket provider: projects, assignable people, iterations, issue types
//! and required fields of a new ticket (`/api/tickets/…`).

use cockpit_core::api::{
    AssignableResponse, IssueTypesResponse, IterationsResponse, RequiredFieldsResponse,
    TicketProjectsResponse,
};
use feature_ui::t;
use gloo_net::http::Request;

use super::{CallError, rejection};

/// The projects of the active provider (`GET /api/tickets/projects`).
pub async fn fetch_ticket_projects() -> Result<TicketProjectsResponse, CallError> {
    let resp = Request::get("/api/tickets/projects")
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<TicketProjectsResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

/// People the active provider lets you assign tickets to, matching `query`; it asks by the
/// project or by the repo, whichever it needs (`GET /api/tickets/assignable`, read only).
pub async fn fetch_ticket_assignable(
    project: &str,
    repo: &str,
    query: &str,
) -> Result<AssignableResponse, CallError> {
    let resp = Request::get("/api/tickets/assignable")
        .query([("project", project), ("repo", repo), ("query", query)])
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

/// The open sprints a ticket of `project` can move to (`GET /api/tickets/iterations`, read only).
pub async fn fetch_ticket_iterations(project: &str) -> Result<IterationsResponse, CallError> {
    let resp = Request::get("/api/tickets/iterations")
        .query([("project", project)])
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<IterationsResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

/// The issue types a new ticket of `project` can have (`GET /api/tickets/issue-types`, read only).
pub async fn fetch_ticket_issue_types(project: &str) -> Result<IssueTypesResponse, CallError> {
    let resp = Request::get("/api/tickets/issue-types")
        .query([("project", project)])
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<IssueTypesResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

/// The fields a new ticket of `project` with the issue type `issue_type` (its ID) needs beyond
/// the usual ones (`GET /api/tickets/create-fields`, read only).
pub async fn fetch_ticket_create_fields(
    project: &str,
    issue_type: &str,
) -> Result<RequiredFieldsResponse, CallError> {
    let resp = Request::get("/api/tickets/create-fields")
        .query([("project", project), ("issue_type", issue_type)])
        .send()
        .await
        .map_err(|_| CallError::Unreachable)?;
    if !resp.ok() {
        return Err(rejection(resp).await);
    }
    resp.json::<RequiredFieldsResponse>()
        .await
        .map_err(|_| CallError::Rejected(t!(ServerGarbled)))
}

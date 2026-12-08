//! `GET /api/jira/create-fields?project=…&issue_type=…`: the fields a new ticket of the project
//! and issue type needs beyond the ones every ticket has (read only).

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use cockpit_core::api::JiraCreateFieldsResponse;
use cockpit_core::jira_ticket::is_issue_type_id;
use cockpit_i18n::msg;

use super::{AppState, action_error};
use crate::sync::ActionFailure;

pub(super) async fn jira_create_fields(
    State(state): State<AppState>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let get = |k: &str| q.get(k).map(String::as_str).unwrap_or_default();
    match state
        .jira_create_fields(get("project"), get("issue_type"))
        .await
    {
        Ok(answer) => Json(answer).into_response(),
        Err(e) => action_error(e),
    }
}

impl AppState {
    /// Without Jira or key: `active: false`. A bad project key or issue type ID is refused
    /// before Jira is asked.
    async fn jira_create_fields(
        &self,
        project: &str,
        issue_type: &str,
    ) -> Result<JiraCreateFieldsResponse, ActionFailure> {
        if self.sources().jira.is_none() {
            return Ok(JiraCreateFieldsResponse::default());
        }
        if !cockpit_core::is_project_key(project) {
            return Err(ActionFailure::Plan(msg!(
                IntegrationsJiraBadProjectKey,
                project = project
            )));
        }
        if !is_issue_type_id(issue_type) {
            return Err(ActionFailure::Plan(msg!(
                IntegrationsJiraCreateBadIssueType,
                id = issue_type
            )));
        }
        self.oauth_refresh().await;
        let s = self.clone();
        let client = tokio::task::spawn_blocking(move || s.jira_client())
            .await
            .map_err(|_| ActionFailure::Internal)?;
        let Some(client) = client else {
            return Ok(JiraCreateFieldsResponse::default());
        };
        let client =
            client.map_err(|e| ActionFailure::Plan(msg!(ServerRunJiraError, error = e.msg())))?;
        let fields = client
            .create_fields(project, issue_type)
            .await
            .map_err(|e| {
                tracing::warn!("Jira required fields: {e}");
                ActionFailure::Service(msg!(
                    ServerRunServiceFailed,
                    service = "Jira".to_string(),
                    error = e.msg()
                ))
            })?;
        Ok(JiraCreateFieldsResponse {
            active: true,
            fields,
        })
    }
}

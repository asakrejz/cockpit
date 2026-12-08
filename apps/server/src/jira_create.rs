//! A new Jira ticket: the issue types a project offers (read only) and the flow that creates the
//! ticket. Creating happens only for an action the user clicked; Jira's answer (key and page) is
//! booked into the workspace by the same action.

use cockpit_core::api::{ActionResponse, JiraIssueTypesResponse};
use cockpit_core::{Action, Actor, CreatedJiraTicket};
use cockpit_i18n::msg;

use crate::app::{AppState, now_ms};
use crate::live::Error as LiveError;
use crate::sync::ActionFailure;

impl AppState {
    /// The issue types a new ticket of `project` can have. Without Jira or key: `active: false`.
    pub(crate) async fn jira_issue_types(
        &self,
        project: &str,
    ) -> Result<JiraIssueTypesResponse, ActionFailure> {
        if self.sources().jira.is_none() {
            return Ok(JiraIssueTypesResponse::default());
        }
        if !cockpit_core::is_project_key(project) {
            return Err(ActionFailure::Plan(msg!(
                IntegrationsJiraBadProjectKey,
                project = project
            )));
        }
        self.oauth_refresh().await;
        let s = self.clone();
        let client = tokio::task::spawn_blocking(move || s.jira_client())
            .await
            .map_err(|_| ActionFailure::Internal)?;
        let Some(client) = client else {
            return Ok(JiraIssueTypesResponse::default());
        };
        let client =
            client.map_err(|e| ActionFailure::Plan(msg!(ServerRunJiraError, error = e.msg())))?;
        let types = client.issue_types(project).await.map_err(|e| {
            tracing::warn!("Jira issue types: {e}");
            ActionFailure::Service(msg!(
                ServerRunServiceFailed,
                service = "Jira".to_string(),
                error = e.msg()
            ))
        })?;
        Ok(JiraIssueTypesResponse {
            active: true,
            types,
        })
    }

    /// Creates the ticket of an `Action::CreateJiraTicket` in Jira and then books it. The rules
    /// run first on a copy with a made-up answer, so nothing reaches Jira that would be refused
    /// afterwards. What the browser sent as `created` is never used.
    pub(crate) async fn jira_ticket_flow(
        &self,
        action: Action,
    ) -> Result<ActionResponse, ActionFailure> {
        let Action::CreateJiraTicket {
            project,
            issue_type,
            summary,
            description,
            fields,
            ..
        } = action
        else {
            return Err(ActionFailure::Internal);
        };
        let project = project.trim().to_string();
        let inner = &self.inner;
        let _lock = inner.lock.lock().await;
        let before = inner.live.copy();
        let trial = Action::CreateJiraTicket {
            project: project.clone(),
            issue_type: issue_type.clone(),
            summary: summary.clone(),
            description: description.clone(),
            created: Some(CreatedJiraTicket {
                id: "cockpit-trial-new-ticket".into(),
                key: format!("{project}-0"),
                url: String::new(),
            }),
            fields: fields.clone(),
        };
        before
            .clone()
            .apply(trial, Actor::User, now_ms())
            .map_err(ActionFailure::Rule)?;

        let services = self.services().await;
        let Some(client) = services.jira.as_ref().map(|j| &j.client) else {
            return Err(ActionFailure::Plan(msg!(IntegrationsJiraNotSetUp)));
        };
        let made = client
            .create_ticket(&project, &issue_type, &summary, &description, &fields)
            .await
            .map_err(|e| {
                tracing::warn!("Jira: creating a ticket failed: {e}");
                ActionFailure::Service(msg!(
                    ServerRunServiceFailed,
                    service = "Jira".to_string(),
                    error = e.msg()
                ))
            })?;
        inner
            .written
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let done = Action::CreateJiraTicket {
            project,
            issue_type,
            summary,
            description,
            created: Some(made),
            fields,
        };
        match self.local_apply(done, Actor::User).await {
            Ok(answer) => Ok(answer),
            Err(LiveError::Action(e)) => Err(ActionFailure::Service(msg!(
                ServerRunServiceDoneNotApplied,
                error = e.msg()
            ))),
            Err(LiveError::Save(m)) => Err(ActionFailure::Save(m)),
        }
    }
}

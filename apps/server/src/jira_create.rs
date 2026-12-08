//! A new Jira ticket: the issue types a project offers (read only) and the flow that creates the
//! ticket. Creating happens only for an action the user clicked; Jira's answer (key and page) is
//! booked into the workspace by the same action. Sprint, assignee and priority chosen with it
//! follow as actions of their own on the new ticket.

use cockpit_core::api::{ActionResponse, JiraIssueTypesResponse};
use cockpit_core::{Action, ActionError, Actor, CreatedJiraTicket};
use cockpit_i18n::{ArgValue, Msg, msg};
use cockpit_integrations::Services;
use cockpit_integrations::outbound::plan_call;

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
    ///
    /// The chosen sprint, assignee and priority are set one after another once the ticket is
    /// booked. A step that fails leaves the ticket as it is, the other steps still run, and the
    /// error names every step that failed.
    pub(crate) async fn jira_ticket_flow(
        &self,
        action: Action,
    ) -> Result<ActionResponse, ActionFailure> {
        let Action::CreateJiraTicket {
            project,
            issue_type,
            summary,
            description,
            sprint,
            assignee,
            priority,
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
            sprint: sprint.clone(),
            assignee: assignee.clone(),
            priority,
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
        let (item, key) = (made.id.clone(), made.key.clone());
        let done = Action::CreateJiraTicket {
            project,
            issue_type,
            summary,
            description,
            created: Some(made),
            sprint: sprint.clone(),
            assignee: assignee.clone(),
            priority,
            fields,
        };
        let mut answer = match self.local_apply(done, Actor::User).await {
            Ok(answer) => answer,
            Err(LiveError::Action(e)) => {
                return Err(ActionFailure::Service(msg!(
                    ServerRunServiceDoneNotApplied,
                    error = e.msg()
                )));
            }
            Err(LiveError::Save(m)) => return Err(ActionFailure::Save(m)),
        };

        let steps = [
            sprint.map(|sprint| Action::MoveToSprint {
                item: item.clone(),
                sprint: Some(sprint),
            }),
            assignee.map(|person| Action::AssignTicket {
                item: item.clone(),
                person,
            }),
            priority.map(|priority| Action::SetPriority {
                item: item.clone(),
                priority,
            }),
        ];
        let mut failed: Vec<Msg> = Vec::new();
        for step in steps.into_iter().flatten() {
            match self.new_ticket_step(&services, &step).await {
                Ok(Some(next)) => {
                    answer.revision = next.revision;
                    answer.logged += next.logged;
                }
                Ok(None) => {}
                Err(error) => {
                    let message = step_failed(&step, error);
                    tracing::warn!("Jira: {key}: {}", message.render(cockpit_i18n::Lang::En));
                    failed.push(message);
                }
            }
        }
        if failed.is_empty() {
            Ok(answer)
        } else {
            Err(ActionFailure::Service(msg!(
                InboxNewTicketIncomplete,
                key = key,
                steps = ArgValue::joined(failed, " ")
            )))
        }
    }

    /// One choice on the ticket Jira has just created, on the course of any action: the rules,
    /// then Jira, then the booking. The caller holds the lock. `None`: nothing was to book.
    async fn new_ticket_step(
        &self,
        services: &Services,
        action: &Action,
    ) -> Result<Option<ActionResponse>, Msg> {
        let before = self.inner.live.copy();
        let mut after = before.clone();
        // The booked ticket holds placeholders (nobody, medium priority) while Jira applies its
        // own defaults. A choice equal to a placeholder therefore still goes to Jira.
        let books = match after.apply(action.clone(), Actor::User, now_ms()) {
            Ok(_) => true,
            Err(ActionError::Unchanged) => false,
            Err(e) => return Err(e.msg()),
        };
        let targets = services.targets(self.agent_repos().default);
        if let Some(call) = plan_call(&before, &after, action, &targets).map_err(|e| e.0)? {
            services.execute(&call).await.map_err(|e| e.msg())?;
            self.inner
                .written
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        if !books {
            return Ok(None);
        }
        match self.local_apply(action.clone(), Actor::User).await {
            Ok(answer) => Ok(Some(answer)),
            Err(LiveError::Action(e)) => Err(msg!(ServerRunServiceDoneNotApplied, error = e.msg())),
            Err(LiveError::Save(m)) => Err(Msg::raw(m)),
        }
    }
}

/// Says which choice of a new ticket was not set, and why.
fn step_failed(step: &Action, error: Msg) -> Msg {
    match step {
        Action::MoveToSprint { .. } => msg!(InboxNewTicketSprintFailed, error = error),
        Action::AssignTicket { .. } => msg!(InboxNewTicketAssigneeFailed, error = error),
        _ => msg!(InboxNewTicketPriorityFailed, error = error),
    }
}

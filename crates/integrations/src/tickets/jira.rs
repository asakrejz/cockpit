//! The Jira module: its connection, its outward calls and which action becomes which of them.

use cockpit_core::{Action, Loaded, TicketStatus, Workspace};
use cockpit_i18n::msg;

use super::{PlanInput, TicketProvider};
use crate::Error;
use crate::jira::{FieldPrefs, JiraClient};
use crate::outbound::{JiraAssignee, JiraEdit, PlanError};

/// Jira as the source of tickets.
pub struct JiraService {
    pub client: JiraClient,
    pub jql: String,
    /// The query fetches all tickets of a project ([`crate::jira::jql_for_project`]): whatever
    /// is neither assigned nor watched then shows up with the reason `reason.in_project`.
    pub in_project: bool,
    /// Which fields the detail view hides or puts first.
    pub fields: FieldPrefs,
}

/// An outward call at Jira.
#[derive(Clone, Debug, PartialEq)]
pub enum JiraCall {
    Comment {
        key: String,
        text: String,
    },
    Status {
        key: String,
        status: TicketStatus,
    },
    /// Into the sprint with Jira's number `sprint`, or into the backlog (`None`).
    Sprint {
        key: String,
        sprint: Option<u64>,
    },
    /// Assignee, priority, or title and description of a ticket.
    Edit {
        key: String,
        edit: JiraEdit,
    },
}

impl TicketProvider for JiraService {
    const ID: cockpit_core::TicketProvider = cockpit_core::TicketProvider::Jira;
    type Call = JiraCall;

    async fn load(&self, _known: &Workspace, _now_ms: u64) -> Result<Loaded, Error> {
        crate::sync::jira_load(&self.client, &self.jql, self.in_project, &self.fields).await
    }

    /// Without a connection every action stays local.
    fn plan(input: &PlanInput<'_>) -> Result<Option<JiraCall>, PlanError> {
        let &PlanInput {
            item,
            action,
            connected,
            ..
        } = input;
        if !connected {
            return Ok(None);
        }
        let key = || item.key.clone();
        // A comment needs no ticket kind; every other change does.
        if let Action::Reply { text, .. } = action {
            let text = text.trim().to_string();
            return Ok((!text.is_empty()).then(|| JiraCall::Comment { key: key(), text }));
        }
        if !item.is_ticket() {
            return Ok(None);
        }
        let edit = match action {
            Action::SetStatus { status, .. } => {
                return Ok(Some(JiraCall::Status {
                    key: key(),
                    status: *status,
                }));
            }
            Action::MoveToSprint { sprint, .. } => {
                return Ok(Some(JiraCall::Sprint {
                    key: key(),
                    sprint: sprint.as_ref().and_then(cockpit_core::Sprint::jira_id),
                }));
            }
            Action::EditTicket {
                title, description, ..
            } => {
                let (title, description) = (title.trim(), description.trim());
                let summary = (title != item.title).then(|| title.to_string());
                let description =
                    (description != item.description).then(|| description.to_string());
                if summary.is_none() && description.is_none() {
                    return Ok(None);
                }
                JiraEdit::Fields {
                    summary,
                    description,
                }
            }
            Action::AssignTicket { person, .. } => JiraEdit::Assign(if person.me {
                JiraAssignee::Me
            } else if person.nobody {
                JiraAssignee::Nobody
            } else {
                let name = person.name.trim().to_string();
                let Some(project) = item.project() else {
                    return Err(PlanError(msg!(
                        IntegrationsJiraEditNoAccount,
                        name = name,
                        key = &item.key
                    )));
                };
                JiraAssignee::Named {
                    name,
                    project: project.to_string(),
                }
            }),
            Action::SetPriority { priority, .. } => JiraEdit::Priority(*priority),
            _ => return Ok(None),
        };
        Ok(Some(JiraCall::Edit { key: key(), edit }))
    }

    async fn execute(&self, call: &JiraCall) -> Result<(), Error> {
        self.client.execute(call).await
    }
}

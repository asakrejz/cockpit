//! The Jira module: its connection, its outward calls and which action becomes which of them.

use cockpit_core::api::{IssueType, RequiredField, TicketProject};
use cockpit_core::{
    Action, CreatedTicket, Loaded, NewTicket, Person, TicketStatus, Workspace, sprints,
};
use cockpit_i18n::msg;

use super::{AssignScope, Iterations, PlanInput, TicketCreation, TicketProvider};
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

    async fn projects(&self, _known: &Workspace) -> Result<Vec<TicketProject>, Error> {
        Ok(self
            .client
            .projects()
            .await?
            .into_iter()
            .map(|p| TicketProject {
                key: p.key,
                name: p.name,
            })
            .collect())
    }

    async fn issue_types(&self, project: &str) -> Result<Vec<IssueType>, Error> {
        self.client.issue_types(project).await
    }

    async fn required_fields(
        &self,
        project: &str,
        issue_type: &str,
    ) -> Result<Vec<RequiredField>, Error> {
        self.client.create_fields(project, issue_type).await
    }

    /// The open sprints of the project's boards plus the open sprints its synced tickets stand
    /// in. When the boards cannot be read (for example a sign-in without the rights of Jira
    /// Software) the synced ones remain and `complete` is `false`.
    async fn iterations(&self, project: &str, known: &Workspace) -> Result<Iterations, Error> {
        if !cockpit_core::is_project_key(project) {
            return Err(Error::Coded(msg!(
                IntegrationsJiraBadProjectKey,
                project = project
            )));
        }
        let (listed, complete) = match self.client.open_sprints(project).await {
            Ok(list) => (list, true),
            Err(_) => (Vec::new(), false),
        };
        Ok(Iterations {
            sprints: sprints::sprint_choices(&listed, &known.known_sprints(project)),
            complete,
        })
    }

    async fn assignable(&self, scope: &AssignScope<'_>, query: &str) -> Result<Vec<Person>, Error> {
        self.client.assignable_people(scope.project, query).await
    }

    async fn create(&self, new: &NewTicket, _known: &Workspace) -> Result<TicketCreation, Error> {
        let Some(issue_type) = new.issue_type.as_deref() else {
            return Err(Error::Config("a Jira ticket needs an issue type".into()));
        };
        self.client
            .create_ticket(
                &new.project,
                issue_type,
                &new.title,
                &new.description,
                &new.fields,
            )
            .await
            .map(|ticket| CreatedTicket::Jira(ticket).into())
    }
}

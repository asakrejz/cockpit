//! The GitHub Projects module: its connection, its outward calls and which action becomes which
//! of them.

use cockpit_core::api::{IssueType, RequiredField, TicketProject};
use cockpit_core::status_mapping::ProjectStatusOverrides;
use cockpit_core::{Action, CreatedTicket, FieldInput, Loaded, NewTicket, Person, Workspace};
use cockpit_i18n::{Msg, msg};

use super::{AssignScope, Iterations, PlanInput, TicketCreation, TicketProvider};
use crate::Error;
use crate::github::GitHubClient;
use crate::github::projects::{Assignee, IssueWrite, priority_of};
use crate::outbound::PlanError;

/// GitHub Projects as the source of tickets.
pub struct ProjectsService {
    pub client: GitHubClient,
    /// The projects chosen in the configuration.
    pub projects: Vec<cockpit_core::ProjectRef>,
    /// The field that counts as the ticket status (default `Status`).
    pub status_field: Option<String>,
    pub status_overrides: ProjectStatusOverrides,
    /// The field that holds the team (default `Team`).
    pub team_field: Option<String>,
}

/// An outward call at GitHub Projects.
#[derive(Clone, Debug, PartialEq)]
pub enum ProjectsCall {
    /// Set a field of an item (the status is the field of its column).
    Field {
        project_id: String,
        item_id: String,
        field_id: String,
        /// `None` clears the field.
        value: Option<FieldInput>,
    },
    /// Title and body of a draft issue.
    DraftEdit {
        draft_id: String,
        title: String,
        body: String,
    },
    /// A change at the issue itself (comment, state, text, assignee, label).
    Issue {
        repo: String,
        number: u32,
        write: IssueWrite,
    },
}

impl TicketProvider for ProjectsService {
    const ID: cockpit_core::TicketProvider = cockpit_core::TicketProvider::GitHubProjects;
    type Call = ProjectsCall;

    async fn load(&self, known: &Workspace, now_ms: u64) -> Result<Loaded, Error> {
        crate::sync::projects_load(self, known, (now_ms / 1000) as i64).await
    }

    /// A ticket from a project needs the connection: without it the action is refused, so nothing
    /// is changed locally either, because the next sync would undo it.
    fn plan(input: &PlanInput<'_>) -> Result<Option<ProjectsCall>, PlanError> {
        let &PlanInput {
            before,
            item,
            action,
            connected,
        } = input;
        if !matches!(
            action,
            Action::Reply { .. }
                | Action::SetStatus { .. }
                | Action::EditTicket { .. }
                | Action::AssignTicket { .. }
                | Action::SetPriority { .. }
                | Action::SetLabel { .. }
                | Action::SetIssueClosed { .. }
                | Action::SetProjectField { .. }
        ) {
            return Ok(None);
        }
        let Some(p) = item.project.as_ref() else {
            return Ok(None);
        };
        let fail = |m: Msg| Err(PlanError(m));
        if !connected {
            return fail(msg!(IntegrationsPlanProjectsOff));
        }
        let issue = || -> Option<(String, u32)> { Some((item.repo.clone()?, p.number?)) };
        let field_call = |field_id: &str, value: Option<FieldInput>| ProjectsCall::Field {
            project_id: p.project_id.clone(),
            item_id: p.item_id.clone(),
            field_id: field_id.to_string(),
            value,
        };
        let issue_call = |write: IssueWrite| {
            issue().map(|(repo, number)| ProjectsCall::Issue {
                repo,
                number,
                write,
            })
        };
        Ok(match action {
            Action::Reply { text, .. } => {
                let text = text.trim().to_string();
                if text.is_empty() {
                    return Ok(None);
                }
                if p.draft {
                    return fail(msg!(IntegrationsPlanDraftNoComments));
                }
                issue_call(IssueWrite::Comment(text))
            }
            Action::SetStatus { status, .. } => {
                let Some(meta) = before.sync.project(&p.project_id) else {
                    return fail(msg!(IntegrationsPlanNoProject));
                };
                let Some(def) = meta.status_def() else {
                    return fail(msg!(IntegrationsPlanNoStatusField));
                };
                let Some(option) = meta.status_option_for(*status) else {
                    return fail(msg!(IntegrationsPlanNoColumn, status = status.name_msg()));
                };
                Some(field_call(
                    &def.id,
                    Some(FieldInput::Select(option.id.clone())),
                ))
            }
            Action::EditTicket {
                title, description, ..
            } => {
                let (title, body) = (title.trim().to_string(), description.trim().to_string());
                if p.draft {
                    Some(ProjectsCall::DraftEdit {
                        draft_id: p.content_id.clone(),
                        title,
                        body,
                    })
                } else {
                    issue_call(IssueWrite::Edit { title, body })
                }
            }
            Action::AssignTicket { person, .. } => {
                if p.draft {
                    return fail(msg!(IntegrationsPlanDraftNoAssignee));
                }
                let who = if *person == Person::me() {
                    Assignee::Me
                } else if person.nobody {
                    Assignee::Nobody
                } else {
                    Assignee::Login(person.name.clone())
                };
                issue_call(IssueWrite::Assign(who))
            }
            Action::SetPriority { priority, .. } => {
                let Some(meta) = before.sync.project(&p.project_id) else {
                    return fail(msg!(IntegrationsPlanNoProject));
                };
                let def = meta
                    .field_named("Priority")
                    .filter(|d| d.kind == cockpit_core::FieldKind::SingleSelect);
                let option = def.and_then(|d| {
                    d.options
                        .iter()
                        .find(|o| priority_of(&o.name) == *priority)
                        .map(|o| (d.id.clone(), o.id.clone()))
                });
                let Some((field, option)) = option else {
                    return fail(msg!(IntegrationsPlanNoPriority));
                };
                Some(field_call(&field, Some(FieldInput::Select(option))))
            }
            Action::SetLabel { label, on, .. } => issue_call(IssueWrite::Label {
                label: label.trim().to_string(),
                on: *on,
            }),
            Action::SetIssueClosed { closed, .. } => {
                issue_call(IssueWrite::State { closed: *closed })
            }
            Action::SetProjectField {
                field_id, value, ..
            } => Some(field_call(field_id, value.clone())),
            _ => None,
        })
    }

    async fn execute(&self, call: &ProjectsCall) -> Result<(), Error> {
        self.client.project_execute(call).await
    }

    /// The projects the sync has read.
    async fn projects(&self, known: &Workspace) -> Result<Vec<TicketProject>, Error> {
        Ok(known
            .sync
            .projects
            .iter()
            .map(|p| TicketProject {
                key: p.id.clone(),
                name: p.title.clone(),
            })
            .collect())
    }

    async fn issue_types(&self, _project: &str) -> Result<Vec<IssueType>, Error> {
        Ok(Vec::new())
    }

    async fn required_fields(
        &self,
        _project: &str,
        _issue_type: &str,
    ) -> Result<Vec<RequiredField>, Error> {
        Ok(Vec::new())
    }

    /// An iteration is a field of the project, set like the others on the ticket itself.
    async fn iterations(&self, _project: &str, _known: &Workspace) -> Result<Iterations, Error> {
        Ok(Iterations {
            sprints: Vec::new(),
            complete: true,
        })
    }

    async fn assignable(&self, scope: &AssignScope<'_>, query: &str) -> Result<Vec<Person>, Error> {
        let me = self.client.me().await.unwrap_or_default();
        let logins = self.client.assignees(scope.repo, query).await?;
        Ok(logins
            .into_iter()
            .map(|l| {
                if !me.is_empty() && l.eq_ignore_ascii_case(&me) {
                    Person::me()
                } else {
                    Person::new(&l, &crate::text::initials(&l))
                }
            })
            .collect())
    }

    /// The issue in the repository, added to the project, in the column the status stands for.
    async fn create(&self, new: &NewTicket, known: &Workspace) -> Result<TicketCreation, Error> {
        let Some(repo) = new.repo.as_deref() else {
            return Err(Error::Config("an issue needs a repository".into()));
        };
        let column = new
            .status
            .map(|status| {
                let resolve = || {
                    let meta = known.sync.project(&new.project)?;
                    let def = meta.status_def()?;
                    let option = meta.status_option_for(status)?;
                    Some((def.id.as_str(), option.id.as_str()))
                };
                resolve().ok_or_else(|| {
                    Error::Coded(msg!(IntegrationsPlanNoColumn, status = status.name_msg()))
                })
            })
            .transpose()?;
        self.client
            .create_issue_in_project(&new.project, repo, &new.title, &new.description, column)
            .await
            .map(|result| TicketCreation {
                ticket: CreatedTicket::GitHubIssue(result.issue),
                initial_status_warning: result
                    .status_error
                    .map(|e| msg!(InboxNewTicketColumnFailed, error = e.msg())),
            })
    }
}

impl GitHubClient {
    /// Sends one call of the GitHub Projects module.
    pub async fn project_execute(&self, call: &ProjectsCall) -> Result<(), Error> {
        match call {
            ProjectsCall::Field {
                project_id,
                item_id,
                field_id,
                value,
            } => {
                self.set_field(project_id, item_id, field_id, value.as_ref())
                    .await
            }
            ProjectsCall::DraftEdit {
                draft_id,
                title,
                body,
            } => self.update_draft(draft_id, title, body).await,
            ProjectsCall::Issue {
                repo,
                number,
                write,
            } => self.issue_write(repo, *number, write).await,
        }
    }
}

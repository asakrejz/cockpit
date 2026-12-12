//! The OpenProject module: its connection, its outward calls, which action becomes which of
//! them, and the lookups of the pickers. What a user may do to a work package is OpenProject's to
//! say: a call it refuses comes back with its own reason and nothing is booked.

use cockpit_core::api::{IssueType, RequiredField, TicketProject};
use cockpit_core::{
    Action, CreatedTicket, Loaded, NewTicket, Person, Priority, TicketStatus, Workspace, sprints,
};
use cockpit_i18n::msg;

use super::{AssignScope, Iterations, PlanInput, TicketCreation, TicketProvider};
use crate::Error;
use crate::openproject::{OpenProjectClient, version_to_sprint, work_package_id};
use crate::outbound::PlanError;

/// OpenProject as the source of tickets.
pub struct OpenProjectService {
    pub client: OpenProjectClient,
    /// The identifiers of the projects chosen in the configuration; empty = every project the
    /// key can see.
    pub projects: Vec<String>,
}

/// An outward call at OpenProject; `id` is the number of the work package.
#[derive(Clone, Debug, PartialEq)]
pub enum OpenProjectCall {
    Comment {
        id: u64,
        text: String,
    },
    /// To the status that means `status` among those the workflow allows from the current one.
    Status {
        id: u64,
        project: Option<String>,
        status: TicketStatus,
    },
    /// Into the version with OpenProject's number `version`, or out of every version (`None`).
    Version {
        id: u64,
        version: Option<u64>,
    },
    Assign {
        id: u64,
        who: OpenProjectAssignee,
    },
    Priority {
        id: u64,
        priority: Priority,
    },
    /// Title and description; `None` leaves the field as it is.
    Fields {
        id: u64,
        subject: Option<String>,
        description: Option<String>,
    },
}

/// Who a work package goes to. Cockpit does not store OpenProject's numbers of people: the client
/// finds them when it sends the call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenProjectAssignee {
    /// The holder of the key (`GET /api/v3/users/me`).
    Me,
    /// Unassigned.
    Nobody,
    /// The one person with exactly the name `name` among those the project `project` lets work
    /// packages be assigned to.
    Named { name: String, project: String },
}

impl TicketProvider for OpenProjectService {
    const ID: cockpit_core::TicketProvider = cockpit_core::TicketProvider::OpenProject;
    type Call = OpenProjectCall;

    async fn load(&self, known: &Workspace, now_ms: u64) -> Result<Loaded, Error> {
        crate::sync::openproject_load(&self.client, &self.projects, known, now_ms).await
    }

    /// Without a connection every action stays local. What the capabilities do not offer
    /// (labels, closing, project fields) never gets here: the rules refuse it first.
    fn plan(input: &PlanInput<'_>) -> Result<Option<OpenProjectCall>, PlanError> {
        let &PlanInput {
            item,
            action,
            connected,
            ..
        } = input;
        if !connected {
            return Ok(None);
        }
        let id = work_package_id(&item.key)
            .ok_or_else(|| PlanError(msg!(IntegrationsOpenprojectBadKey, key = &item.key)))?;
        // A comment needs no ticket kind; every other change does.
        if let Action::Reply { text, .. } = action {
            let text = text.trim().to_string();
            return Ok((!text.is_empty()).then_some(OpenProjectCall::Comment { id, text }));
        }
        if !item.is_ticket() {
            return Ok(None);
        }
        Ok(Some(match action {
            Action::SetStatus { status, .. } => OpenProjectCall::Status {
                id,
                project: item.project().map(str::to_string),
                status: *status,
            },
            Action::MoveToSprint { sprint, .. } => OpenProjectCall::Version {
                id,
                version: sprint.as_ref().and_then(cockpit_core::Sprint::jira_id),
            },
            Action::EditTicket {
                title, description, ..
            } => {
                let (title, description) = (title.trim(), description.trim());
                let subject = (title != item.title).then(|| title.to_string());
                let description =
                    (description != item.description).then(|| description.to_string());
                if subject.is_none() && description.is_none() {
                    return Ok(None);
                }
                OpenProjectCall::Fields {
                    id,
                    subject,
                    description,
                }
            }
            Action::AssignTicket { person, .. } => OpenProjectCall::Assign {
                id,
                who: if person.me {
                    OpenProjectAssignee::Me
                } else if person.nobody {
                    OpenProjectAssignee::Nobody
                } else {
                    let name = person.name.trim().to_string();
                    let Some(project) = item.project() else {
                        return Err(PlanError(msg!(
                            IntegrationsOpenprojectNoAssignee,
                            name = name,
                            key = &item.key
                        )));
                    };
                    OpenProjectAssignee::Named {
                        name,
                        project: project.to_string(),
                    }
                },
            },
            Action::SetPriority { priority, .. } => OpenProjectCall::Priority {
                id,
                priority: *priority,
            },
            _ => return Ok(None),
        }))
    }

    async fn execute(&self, call: &OpenProjectCall) -> Result<(), Error> {
        self.client.execute(call).await
    }

    /// The projects the key sees, or only the configured ones.
    async fn projects(&self, _known: &Workspace) -> Result<Vec<TicketProject>, Error> {
        Ok(self
            .client
            .projects()
            .await?
            .into_iter()
            .filter(|p| {
                self.projects.is_empty()
                    || self
                        .projects
                        .iter()
                        .any(|c| *c == p.identifier || *c == p.id.to_string())
            })
            .map(|p| TicketProject {
                key: p.identifier,
                name: p.name,
            })
            .collect())
    }

    async fn issue_types(&self, project: &str) -> Result<Vec<IssueType>, Error> {
        self.client.types(project).await
    }

    async fn required_fields(
        &self,
        project: &str,
        issue_type: &str,
    ) -> Result<Vec<RequiredField>, Error> {
        self.client.create_fields(project, issue_type).await
    }

    /// The open versions of the project (a locked or closed one takes no more work packages)
    /// plus the open versions its synced tickets stand in.
    /// When the project's versions cannot be read the synced ones remain and `complete` is
    /// `false`.
    async fn iterations(&self, project: &str, known: &Workspace) -> Result<Iterations, Error> {
        if !cockpit_core::is_project_id(project) {
            return Err(Error::Coded(msg!(
                IntegrationsOpenprojectBadProject,
                project = project
            )));
        }
        let today_s = (crate::http::now_s() / 86_400 * 86_400) as i64;
        let (listed, complete) = match self.client.project_versions(project).await {
            Ok(list) => (
                list.iter()
                    .filter(|v| v.status.trim().eq_ignore_ascii_case("open"))
                    .map(|v| version_to_sprint(v, today_s))
                    .collect(),
                true,
            ),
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
        let Some(kind) = new.issue_type.as_deref() else {
            return Err(Error::Config("a work package needs a type".into()));
        };
        self.client
            .create_work_package(
                &new.project,
                kind,
                &new.title,
                &new.description,
                &new.fields,
            )
            .await
            .map(|ticket| CreatedTicket::OpenProject(ticket).into())
    }
}

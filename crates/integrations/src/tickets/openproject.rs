//! The OpenProject module: its connection and the lookups of the pickers. It only reads: no
//! action becomes a call, so [`OpenProjectCall`] has no value, and an action that would change
//! a work package is refused before anything changes locally (the next sync would undo it).

use cockpit_core::api::{IssueType, RequiredField, TicketProject};
use cockpit_core::{Action, CreatedTicket, Loaded, NewTicket, Person, Workspace, sprints};
use cockpit_i18n::msg;

use super::{AssignScope, Iterations, PlanInput, TicketProvider};
use crate::Error;
use crate::openproject::{OpenProjectClient, version_to_sprint};
use crate::outbound::PlanError;

/// OpenProject as the source of tickets.
pub struct OpenProjectService {
    pub client: OpenProjectClient,
    /// The identifiers of the projects chosen in the configuration; empty = every project the
    /// key can see.
    pub projects: Vec<String>,
}

/// An outward call at OpenProject. There is none yet: the type has no value, so every dispatch
/// over it is a `match` without arms.
#[derive(Clone, Debug, PartialEq)]
pub enum OpenProjectCall {}

impl TicketProvider for OpenProjectService {
    const ID: cockpit_core::TicketProvider = cockpit_core::TicketProvider::OpenProject;
    type Call = OpenProjectCall;

    async fn load(&self, known: &Workspace, now_ms: u64) -> Result<Loaded, Error> {
        crate::sync::openproject_load(&self.client, &self.projects, known, now_ms).await
    }

    /// Every change of a work package is refused: nothing is sent, and changing the entry only
    /// here would be undone by the next sync.
    fn plan(input: &PlanInput<'_>) -> Result<Option<OpenProjectCall>, PlanError> {
        match input.action {
            Action::Reply { .. }
            | Action::SetStatus { .. }
            | Action::MoveToSprint { .. }
            | Action::EditTicket { .. }
            | Action::AssignTicket { .. }
            | Action::SetPriority { .. }
            | Action::SetLabel { .. }
            | Action::SetIssueClosed { .. }
            | Action::SetProjectField { .. } => {
                Err(PlanError(msg!(IntegrationsOpenprojectReadOnly)))
            }
            _ => Ok(None),
        }
    }

    async fn execute(&self, call: &OpenProjectCall) -> Result<(), Error> {
        match *call {}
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

    /// The open versions of the project plus the open versions its synced tickets stand in.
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
                list.iter().map(|v| version_to_sprint(v, today_s)).collect(),
                true,
            ),
            Err(_) => (Vec::new(), false),
        };
        Ok(Iterations {
            sprints: sprints::sprint_choices(&listed, &known.known_sprints(project)),
            complete,
        })
    }

    async fn assignable(
        &self,
        _scope: &AssignScope<'_>,
        _query: &str,
    ) -> Result<Vec<Person>, Error> {
        Ok(Vec::new())
    }

    async fn create(&self, _new: &NewTicket, _known: &Workspace) -> Result<CreatedTicket, Error> {
        Err(Error::Config(
            "OpenProject tickets are read only: nothing can be created".into(),
        ))
    }
}

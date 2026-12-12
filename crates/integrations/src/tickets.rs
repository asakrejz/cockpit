//! The ticket providers as compiled-in modules behind one interface, [`TicketProvider`]. Exactly
//! one of them is active ([`TicketService`]). What a provider can do is described by
//! [`cockpit_core::Capabilities`]; a module plans only calls its capabilities allow.
//!
//! Every dispatch over the providers names each one, so a new provider does not compile until it
//! says how its tickets are loaded and how its calls are planned and sent.

use std::future::Future;

use cockpit_core::api::{IssueType, RequiredField, TicketProject};
use cockpit_core::{Action, CreatedTicket, Item, Loaded, NewTicket, Person, Sprint, Workspace};
use cockpit_i18n::{Msg, msg};

use crate::Error;
use crate::outbound::PlanError;

mod github_projects;
mod jira;
mod openproject;

pub use github_projects::{ProjectsCall, ProjectsService};
pub use jira::{JiraCall, JiraService};
pub use openproject::{OpenProjectAssignee, OpenProjectCall, OpenProjectService};

/// A ticket confirmed by the provider, with any failure to apply the initial status.
#[derive(Debug)]
pub struct TicketCreation {
    pub ticket: CreatedTicket,
    pub initial_status_warning: Option<Msg>,
}

impl From<CreatedTicket> for TicketCreation {
    fn from(ticket: CreatedTicket) -> Self {
        Self {
            ticket,
            initial_status_warning: None,
        }
    }
}

/// The surface of a ticket module. The implementing type is the module with its connection;
/// planning needs none.
pub trait TicketProvider {
    /// The provider this module is.
    const ID: cockpit_core::TicketProvider;
    /// The module's own outward calls.
    type Call;

    /// Fetches the tickets for the sync. `known` is the state of the workspace, `now_ms` the
    /// time of day.
    fn load(
        &self,
        known: &Workspace,
        now_ms: u64,
    ) -> impl Future<Output = Result<Loaded, Error>> + Send;

    /// The call for an action on one of the module's tickets. `Ok(None)`: stays local. Pure.
    fn plan(input: &PlanInput<'_>) -> Result<Option<Self::Call>, PlanError>;

    /// Sends one call.
    fn execute(&self, call: &Self::Call) -> impl Future<Output = Result<(), Error>> + Send;

    /// The projects a new ticket can go into (a project the sync has not seen yet is missing for
    /// a provider that lists only what it synced). `known` is the state of the workspace.
    fn projects(
        &self,
        known: &Workspace,
    ) -> impl Future<Output = Result<Vec<TicketProject>, Error>> + Send;

    /// The issue types a new ticket of `project` can have; empty for a provider without them
    /// ([`cockpit_core::Creation::issue_types`]). Read only.
    fn issue_types(
        &self,
        project: &str,
    ) -> impl Future<Output = Result<Vec<IssueType>, Error>> + Send;

    /// What a new ticket of `project` with the issue type `issue_type` (its ID) requires beyond
    /// the texts; empty for a provider without such fields
    /// ([`cockpit_core::Creation::required_fields`]). Read only.
    fn required_fields(
        &self,
        project: &str,
        issue_type: &str,
    ) -> impl Future<Output = Result<Vec<RequiredField>, Error>> + Send;

    /// Where a ticket of `project` can be planned into: the open sprints of a provider whose
    /// iterations are sprints ([`cockpit_core::IterationKind::Sprint`]), otherwise nothing.
    /// Read only.
    fn iterations(
        &self,
        project: &str,
        known: &Workspace,
    ) -> impl Future<Output = Result<Iterations, Error>> + Send;

    /// People a ticket can be assigned to whose name matches `query`. Read only. You come as
    /// [`Person::me`].
    fn assignable(
        &self,
        scope: &AssignScope<'_>,
        query: &str,
    ) -> impl Future<Output = Result<Vec<Person>, Error>> + Send;

    /// Creates the ticket and returns the provider's answer. The texts, project and choices were
    /// checked against [`cockpit_core::Capabilities`] before; `known` is the state of the
    /// workspace.
    fn create(
        &self,
        new: &NewTicket,
        known: &Workspace,
    ) -> impl Future<Output = Result<TicketCreation, Error>> + Send;
}

/// What the lookup of assignable people asks about; a provider takes the part it needs
/// ([`cockpit_core::AssigneesOf`]).
#[derive(Clone, Copy, Debug)]
pub struct AssignScope<'a> {
    pub project: &'a str,
    pub repo: &'a str,
}

/// The iterations a ticket can be planned into.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Iterations {
    /// Active ones first ([`cockpit_core::sprints::sprint_choices`]).
    pub sprints: Vec<Sprint>,
    /// `false` when the provider's boards could not be read: the list then holds only what the
    /// synced tickets stand in.
    pub complete: bool,
}

/// What a module plans from: an action on one of its synced tickets.
#[derive(Clone, Copy, Debug)]
pub struct PlanInput<'a> {
    /// The state before the action.
    pub before: &'a Workspace,
    /// The ticket the action is about.
    pub item: &'a Item,
    pub action: &'a Action,
    /// The module is the connected provider.
    pub connected: bool,
}

/// An outward call of a ticket module.
#[derive(Clone, Debug, PartialEq)]
pub enum TicketCall {
    Jira(JiraCall),
    GitHubProjects(ProjectsCall),
    OpenProject(OpenProjectCall),
}

impl TicketCall {
    /// The provider whose module sends this call.
    pub fn provider(&self) -> cockpit_core::TicketProvider {
        match self {
            TicketCall::Jira(_) => JiraService::ID,
            TicketCall::GitHubProjects(_) => ProjectsService::ID,
            TicketCall::OpenProject(_) => OpenProjectService::ID,
        }
    }
}

/// The active ticket provider with its connection.
pub enum TicketService {
    Jira(JiraService),
    GitHubProjects(ProjectsService),
    OpenProject(OpenProjectService),
}

impl TicketService {
    pub fn provider(&self) -> cockpit_core::TicketProvider {
        match self {
            TicketService::Jira(_) => JiraService::ID,
            TicketService::GitHubProjects(_) => ProjectsService::ID,
            TicketService::OpenProject(_) => OpenProjectService::ID,
        }
    }

    /// The name of the service for messages.
    pub fn service(&self) -> &'static str {
        match self {
            TicketService::Jira(_) => "Jira",
            TicketService::GitHubProjects(_) => "GitHub",
            TicketService::OpenProject(_) => "OpenProject",
        }
    }

    /// Fetches the tickets of the provider, see [`TicketProvider::load`].
    pub(crate) async fn load(&self, known: &Workspace, now_ms: u64) -> Result<Loaded, Error> {
        match self {
            TicketService::Jira(j) => j.load(known, now_ms).await,
            TicketService::GitHubProjects(p) => p.load(known, now_ms).await,
            TicketService::OpenProject(o) => o.load(known, now_ms).await,
        }
    }

    /// See [`TicketProvider::projects`].
    pub async fn projects(&self, known: &Workspace) -> Result<Vec<TicketProject>, Error> {
        match self {
            TicketService::Jira(j) => j.projects(known).await,
            TicketService::GitHubProjects(p) => p.projects(known).await,
            TicketService::OpenProject(o) => o.projects(known).await,
        }
    }

    /// See [`TicketProvider::issue_types`].
    pub async fn issue_types(&self, project: &str) -> Result<Vec<IssueType>, Error> {
        match self {
            TicketService::Jira(j) => j.issue_types(project).await,
            TicketService::GitHubProjects(p) => p.issue_types(project).await,
            TicketService::OpenProject(o) => o.issue_types(project).await,
        }
    }

    /// See [`TicketProvider::required_fields`].
    pub async fn required_fields(
        &self,
        project: &str,
        issue_type: &str,
    ) -> Result<Vec<RequiredField>, Error> {
        match self {
            TicketService::Jira(j) => j.required_fields(project, issue_type).await,
            TicketService::GitHubProjects(p) => p.required_fields(project, issue_type).await,
            TicketService::OpenProject(o) => o.required_fields(project, issue_type).await,
        }
    }

    /// See [`TicketProvider::iterations`].
    pub async fn iterations(&self, project: &str, known: &Workspace) -> Result<Iterations, Error> {
        match self {
            TicketService::Jira(j) => j.iterations(project, known).await,
            TicketService::GitHubProjects(p) => p.iterations(project, known).await,
            TicketService::OpenProject(o) => o.iterations(project, known).await,
        }
    }

    /// See [`TicketProvider::assignable`].
    pub async fn assignable(
        &self,
        scope: &AssignScope<'_>,
        query: &str,
    ) -> Result<Vec<Person>, Error> {
        match self {
            TicketService::Jira(j) => j.assignable(scope, query).await,
            TicketService::GitHubProjects(p) => p.assignable(scope, query).await,
            TicketService::OpenProject(o) => o.assignable(scope, query).await,
        }
    }

    /// See [`TicketProvider::create`].
    pub async fn create(
        &self,
        new: &NewTicket,
        known: &Workspace,
    ) -> Result<TicketCreation, Error> {
        match self {
            TicketService::Jira(j) => j.create(new, known).await,
            TicketService::GitHubProjects(p) => p.create(new, known).await,
            TicketService::OpenProject(o) => o.create(new, known).await,
        }
    }
}

/// The ticket an action changes at its provider.
fn ticket_of(action: &Action) -> Option<&str> {
    match action {
        Action::Reply { item, .. }
        | Action::SetStatus { item, .. }
        | Action::MoveToSprint { item, .. }
        | Action::EditTicket { item, .. }
        | Action::AssignTicket { item, .. }
        | Action::SetPriority { item, .. }
        | Action::SetLabel { item, .. }
        | Action::SetIssueClosed { item, .. }
        | Action::SetProjectField { item, .. } => Some(item),
        _ => None,
    }
}

/// The call for an action on a synced ticket, planned by the module of the ticket's source;
/// `connected` names the provider that is connected. `None`: the action is not about a synced
/// ticket of a provider.
pub(crate) fn plan(
    before: &Workspace,
    action: &Action,
    connected: Option<cockpit_core::TicketProvider>,
) -> Option<Result<Option<TicketCall>, PlanError>> {
    let id = ticket_of(action)?;
    let item = before.item(id).filter(|i| before.sync.is_synced(&i.id))?;
    let provider = cockpit_core::TicketProvider::ALL
        .into_iter()
        .find(|p| p.source() == item.source)?;
    let input = PlanInput {
        before,
        item,
        action,
        connected: connected == Some(provider),
    };
    Some(match provider {
        cockpit_core::TicketProvider::Jira => {
            JiraService::plan(&input).map(|c| c.map(TicketCall::Jira))
        }
        cockpit_core::TicketProvider::GitHubProjects => {
            ProjectsService::plan(&input).map(|c| c.map(TicketCall::GitHubProjects))
        }
        cockpit_core::TicketProvider::OpenProject => {
            OpenProjectService::plan(&input).map(|c| c.map(TicketCall::OpenProject))
        }
    })
}

/// Sends a ticket call through the module it belongs to. Only the active provider has a
/// connection, so a call of another one is refused.
pub(crate) async fn execute(
    active: Option<&TicketService>,
    call: &TicketCall,
) -> Result<(), Error> {
    match (call, active) {
        (TicketCall::Jira(c), Some(TicketService::Jira(j))) => j.execute(c).await,
        (TicketCall::GitHubProjects(c), Some(TicketService::GitHubProjects(p))) => {
            p.execute(c).await
        }
        (TicketCall::OpenProject(c), Some(TicketService::OpenProject(o))) => o.execute(c).await,
        (TicketCall::Jira(_), _) => Err(Error::Coded(msg!(IntegrationsJiraNotSetUp))),
        (TicketCall::GitHubProjects(_), _) => Err(Error::Coded(msg!(IntegrationsPlanProjectsOff))),
        (TicketCall::OpenProject(_), _) => Err(Error::Coded(msg!(IntegrationsOpenprojectNotSetUp))),
    }
}

//! The ticket providers as compiled-in modules behind one interface, [`TicketProvider`]. Exactly
//! one of them is active ([`TicketService`]). What a provider can do is described by
//! [`cockpit_core::Capabilities`]; a module plans only calls its capabilities allow.
//!
//! Every dispatch over the providers names each one, so a new provider does not compile until it
//! says how its tickets are loaded and how its calls are planned and sent.

use std::future::Future;

use cockpit_core::{Action, Item, Loaded, Workspace};
use cockpit_i18n::msg;

use crate::Error;
use crate::github::GitHubClient;
use crate::outbound::PlanError;

mod github_projects;
mod jira;

pub use github_projects::{ProjectsCall, ProjectsService};
pub use jira::{JiraCall, JiraService};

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
}

impl TicketCall {
    /// The provider whose module sends this call.
    pub fn provider(&self) -> cockpit_core::TicketProvider {
        match self {
            TicketCall::Jira(_) => JiraService::ID,
            TicketCall::GitHubProjects(_) => ProjectsService::ID,
        }
    }
}

/// The active ticket provider with its connection.
pub enum TicketService {
    Jira(JiraService),
    GitHubProjects(ProjectsService),
}

impl TicketService {
    pub fn provider(&self) -> cockpit_core::TicketProvider {
        match self {
            TicketService::Jira(_) => JiraService::ID,
            TicketService::GitHubProjects(_) => ProjectsService::ID,
        }
    }

    /// Fetches the tickets of the provider, see [`TicketProvider::load`].
    pub(crate) async fn load(&self, known: &Workspace, now_ms: u64) -> Result<Loaded, Error> {
        match self {
            TicketService::Jira(j) => j.load(known, now_ms).await,
            TicketService::GitHubProjects(p) => p.load(known, now_ms).await,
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
    })
}

/// Sends a ticket call through the module it belongs to. A GitHub Projects call goes through
/// `github` when that module is not the active one.
pub(crate) async fn execute(
    active: Option<&TicketService>,
    github: Option<&GitHubClient>,
    call: &TicketCall,
) -> Result<(), Error> {
    match call {
        TicketCall::Jira(c) => match active {
            Some(TicketService::Jira(j)) => j.execute(c).await,
            Some(TicketService::GitHubProjects(_)) | None => {
                Err(Error::Coded(msg!(IntegrationsJiraNotSetUp)))
            }
        },
        TicketCall::GitHubProjects(c) => match (active, github) {
            (Some(TicketService::GitHubProjects(p)), _) => p.execute(c).await,
            (Some(TicketService::Jira(_)) | None, Some(g)) => g.project_execute(c).await,
            (Some(TicketService::Jira(_)) | None, None) => {
                Err(Error::Coded(msg!(IntegrationsPlanProjectsOff)))
            }
        },
    }
}

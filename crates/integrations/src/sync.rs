//! Fetching for the sync: gets tickets, pull requests, comments, checks and diffs via
//! the clients and packs them as [`Remote`] for `cockpit_core::sync::merge`. This module holds
//! the configured services and the way out for outward calls.
//!
//! If a source fails, its state in the workspace stays unchanged; the error becomes the
//! [`Problem`] of the source.

use cockpit_core::{Loaded, Outcome, Remote, Source, SourceData, Workspace};
use cockpit_i18n::msg;

use crate::Error;
use crate::github::GitHubClient;
use crate::outbound::{Outbound, Targets};
use crate::tickets::{JiraService, ProjectsService, TicketService};

mod load_github;
mod load_jira;
mod load_openproject;
mod load_projects;

pub use load_github::github_load;
pub use load_jira::jira_load;
pub use load_openproject::openproject_load;
pub use load_projects::projects_load;

pub struct GitHubService {
    pub client: GitHubClient,
    /// `owner/name`
    pub repos: Vec<String>,
}

/// The configured services. A source that is missing is off.
#[derive(Default)]
pub struct Services {
    pub github: Option<GitHubService>,
    /// The active ticket provider.
    pub tickets: Option<TicketService>,
}

impl Services {
    pub fn is_empty(&self) -> bool {
        self.github.is_none() && self.tickets.is_none()
    }

    /// Jira, if it is the active ticket provider.
    pub fn jira(&self) -> Option<&JiraService> {
        match &self.tickets {
            Some(TicketService::Jira(j)) => Some(j),
            Some(TicketService::GitHubProjects(_) | TicketService::OpenProject(_)) | None => None,
        }
    }

    /// GitHub Projects, if it is the active ticket provider.
    pub fn projects(&self) -> Option<&ProjectsService> {
        match &self.tickets {
            Some(TicketService::GitHubProjects(p)) => Some(p),
            Some(TicketService::Jira(_) | TicketService::OpenProject(_)) | None => None,
        }
    }

    /// What the plan of an action may use. `default_repo` is the default repo of the agent
    /// (see [`Targets::default_repo`]).
    pub fn targets(&self, default_repo: Option<String>) -> Targets {
        Targets {
            github: self.github.is_some(),
            tickets: self.tickets.as_ref().map(TicketService::provider),
            default_repo,
        }
    }

    /// Runs the call at the responsible service. This is the way out for every outward call: a
    /// ticket call goes through the module of its provider, every other one through GitHub.
    pub async fn execute(&self, a: &Outbound) -> Result<(), Error> {
        match a {
            Outbound::Ticket(call) => crate::tickets::execute(self.tickets.as_ref(), call).await,
            Outbound::GitHubComment { .. }
            | Outbound::GitHubBranch { .. }
            | Outbound::GitHubReview { .. }
            | Outbound::GitHubMerge { .. }
            | Outbound::GitHubRecheck { .. } => match &self.github {
                Some(g) => g.client.execute(a).await,
                None => Err(Error::Coded(msg!(IntegrationsGithubNotSetUp))),
            },
        }
    }

    /// Queries all sources that are not in `paused`. `known` is the state of the
    /// workspace (for diffs that have not changed), `now_ms` the time of day.
    pub async fn fetch(&self, known: &Workspace, now_ms: u64, paused: &[Source]) -> Remote {
        let mut sources = Vec::new();
        if let Some(g) = self
            .github
            .as_ref()
            .filter(|_| !paused.contains(&Source::GitHub))
        {
            let res = github_load(&g.client, &g.repos, known).await;
            sources.push(as_source(Source::GitHub, res, now_ms));
        }
        if let Some(t) = self
            .tickets
            .as_ref()
            .filter(|t| !paused.contains(&t.provider().source()))
        {
            let res = t.load(known, now_ms).await;
            sources.push(as_source(t.provider().source(), res, now_ms));
        }
        Remote { sources }
    }
}

fn as_source(source: Source, res: Result<Loaded, Error>, now_ms: u64) -> SourceData {
    SourceData {
        source,
        outcome: match res {
            Ok(loaded) => Outcome::Loaded(loaded),
            Err(e) => Outcome::Failed(e.problem(now_ms)),
        },
    }
}

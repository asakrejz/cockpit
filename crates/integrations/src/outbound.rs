//! Actions with an effect on the outside: which [`cockpit_core::Action`] goes to which service, and what does
//! the HTTP call look like? Everything here is pure (no network, no clock).
//!
//! * [`plan_call`] tells for an action what has to be done at the service ([`Outbound`]) – or `None`
//!   if the action stays local (other actions, entries from the sample data, source off). An action
//!   on a ticket is planned by the module of its provider ([`crate::tickets`]); pull requests,
//!   branches and checks are planned here.
//! * `Services::execute` sends the call and is the only way out. It and the `execute` of the clients
//!   match every [`Outbound`] variant and every ticket module (no catch-all arm), so a new call does
//!   not compile until it says how it is sent.
//!
//! Only an action that requires `Actor::User` (`Action::required_actor`) can become a call here.
//! `Workspace::apply` checks that and the other rules (e.g. „only you may merge“) **before** the call;
//! the test `only_actions_that_require_the_user_become_calls` walks through every action.

mod jira_edit;
mod plan;
mod request;
mod review;

pub use crate::tickets::{
    JiraCall, OpenProjectAssignee, OpenProjectCall, ProjectsCall, TicketCall,
};
pub use jira_edit::{
    JiraAssignee, JiraEdit, NoAccount, choose_account, choose_priority, jira_assignee_request,
    jira_fields_request, jira_priority_request,
};
pub use plan::plan_call;
pub use request::{
    branch_delete_request, branch_request, check_again_request, choose_transition,
    github_comment_request, jira_comment_request, merge_request, pull_request_request,
    review_request, sprint_field_request, transition_request,
};
pub use review::{LineComment, ReviewData, review_data};

use cockpit_core::{MergeMethod, TicketProvider};
use serde_json::Value;

/// The services that are configured.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Targets {
    pub github: bool,
    /// The ticket provider that is connected.
    pub tickets: Option<TicketProvider>,
    /// The repo a branch for a Jira ticket goes to: the default repo of the agent
    /// (`[agent] repo`, or the only configured one). `None` when there is none or there are
    /// several without a default; the plan then asks the user to set one.
    pub default_repo: Option<String>,
}

/// What has to be done at the service.
#[derive(Clone, Debug, PartialEq)]
pub enum Outbound {
    /// A change of a ticket, in the call type of its provider's module.
    Ticket(TicketCall),
    GitHubComment {
        repo: String,
        number: u32,
        text: String,
    },
    GitHubBranch {
        repo: String,
        name: String,
    },
    GitHubReview {
        repo: String,
        number: u32,
        review: ReviewData,
    },
    GitHubMerge {
        repo: String,
        number: u32,
        method: MergeMethod,
        /// The commit we have seen – a new push makes the merge fail.
        sha: String,
    },
    GitHubRecheck {
        repo: String,
        number: u32,
        check: String,
    },
}

/// The service that sends a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The module of a ticket provider.
    Tickets(TicketProvider),
    /// Pull requests, branches and checks.
    GitHub,
}

impl Outbound {
    /// Which service sends this call.
    pub fn route(&self) -> Route {
        match self {
            Outbound::Ticket(call) => Route::Tickets(call.provider()),
            Outbound::GitHubComment { .. }
            | Outbound::GitHubBranch { .. }
            | Outbound::GitHubReview { .. }
            | Outbound::GitHubMerge { .. }
            | Outbound::GitHubRecheck { .. } => Route::GitHub,
        }
    }

    /// Name of the service for messages.
    pub fn service(&self) -> &'static str {
        match self.route() {
            Route::Tickets(TicketProvider::Jira) => "Jira",
            Route::Tickets(TicketProvider::OpenProject) => "OpenProject",
            Route::Tickets(TicketProvider::GitHubProjects) | Route::GitHub => "GitHub",
        }
    }
}

/// A single HTTP call.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    pub method: &'static str,
    pub path: String,
    pub body: Option<Value>,
}

/// Why an action cannot be mapped to the outside. `Display` gives its English text, for logs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanError(pub cockpit_i18n::Msg);

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.render(cockpit_i18n::Lang::En))
    }
}

#[cfg(test)]
mod tests;

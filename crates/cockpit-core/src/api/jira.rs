//! Wire shapes of the Jira endpoints.

use super::*;

/// A project a new ticket can go into (Jira: its key; GitHub Projects: the node ID of the project).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TicketProject {
    /// What a ticket names the project by: Jira's key (`BAU`) or the node ID.
    pub key: String,
    /// Name, e.g. „Baukasten“.
    #[serde(default)]
    pub name: String,
}

/// Response to `GET /api/tickets/projects`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct TicketProjectsResponse {
    /// `false` if no ticket provider is set up or its key is missing.
    pub active: bool,
    #[serde(default)]
    pub projects: Vec<TicketProject>,
}

/// Response to `GET /api/tickets/iterations?project=…`: where a ticket of the project can be
/// planned into.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct IterationsResponse {
    /// `false` if no ticket provider is set up or its key is missing (the list is then empty).
    pub active: bool,
    /// The open sprints, active ones first (see [`crate::sprints::sprint_choices`]); empty for a
    /// provider whose iterations are fields of the ticket.
    #[serde(default)]
    pub iterations: Vec<crate::Sprint>,
    /// `false` when the provider's boards could not be read: the list then holds only the sprints
    /// the synced tickets stand in, and empty planned sprints are missing.
    #[serde(default)]
    pub complete: bool,
}

/// An issue type a new ticket of a project can have (`Task`, `Bug` …).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct IssueType {
    pub id: String,
    pub name: String,
}

/// Response to `GET /api/tickets/issue-types?project=…`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct IssueTypesResponse {
    /// `false` if no ticket provider is set up or its key is missing (the list is then empty).
    pub active: bool,
    /// In the provider's order; sub-tasks are left out (they need a parent).
    #[serde(default)]
    pub types: Vec<IssueType>,
}

/// What the connection test to Jira failed on (or `Ok`).
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JiraCause {
    /// Jira responds and knows the token.
    Ok,
    /// Address, email or token are still missing.
    #[default]
    Details,
    /// No Jira responds at the address (404 or another page).
    Address,
    /// Jira rejects email or token (401).
    Token,
    /// The token is valid but does not have the necessary rights (403).
    Permission,
    /// No connection (network, VPN, address not found).
    Reachable,
    /// Something else (quota, Jira outage).
    Other,
}

/// Response to `POST /api/jira/check`: read only (`GET /rest/api/3/myself`), never the token.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct JiraCheck {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub cause: JiraCause,
    /// What the check found.
    #[serde(default)]
    pub message: cockpit_i18n::Msg,
    /// On success: the display name under which Jira knows you.
    #[serde(default)]
    pub name: Option<String>,
}

/// Jira details for `config.toml`. `None` leaves the value unchanged, an empty text removes it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct JiraInput {
    #[serde(default)]
    pub site: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub projects: Option<Vec<String>>,
}

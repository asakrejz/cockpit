//! Data model: inbox entries and what belongs to them.

use serde::{Deserialize, Serialize};

mod status;
pub use status::*;

mod people;
pub use people::*;

mod pull_request;
pub use pull_request::*;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Jira,
    /// GitHub pull requests (the review inbox).
    GitHub,
    /// Issues and draft issues of GitHub Projects (v2), used as tickets. A source of its own:
    /// the sync state and the removal of vanished entries are per source, so the pull request sync
    /// never removes an issue and the project sync never a pull request.
    GitHubProject,
    /// Work packages of OpenProject, used as tickets.
    OpenProject,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Jira => "Jira",
            Source::GitHub => "GitHub",
            Source::GitHubProject => "GitHub Projects",
            Source::OpenProject => "OpenProject",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Ticket,
    PullRequest,
}

/// Does the entry belong to me or to someone on the team?
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Mine,
    Team,
}

/// Inbox filter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Mine,
    Team,
    /// Snoozed entries (see [`crate::attention`]).
    Snoozed,
}

impl Filter {
    /// The IDs, in display order.
    pub const IDS: &'static [&'static str] = &["all", "mine", "team", "snoozed"];

    pub fn id(self) -> &'static str {
        match self {
            Filter::All => "all",
            Filter::Mine => "mine",
            Filter::Team => "team",
            Filter::Snoozed => "snoozed",
        }
    }

    pub fn from_id(id: &str) -> Option<Filter> {
        [Filter::All, Filter::Mine, Filter::Team, Filter::Snoozed]
            .into_iter()
            .find(|f| f.id() == id)
    }

    pub fn matches(self, scope: Scope) -> bool {
        match self {
            Filter::All | Filter::Snoozed => true,
            Filter::Mine => scope == Scope::Mine,
            Filter::Team => scope == Scope::Team,
        }
    }
}

/// Inbox filter by source: all, only Jira or only GitHub.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SourceFilter {
    #[default]
    All,
    Jira,
    GitHub,
    /// Tickets from GitHub Projects.
    GitHubProject,
    /// Tickets from OpenProject.
    OpenProject,
}

impl SourceFilter {
    /// The IDs, in display order.
    pub const IDS: &'static [&'static str] = &["all", "jira", "github", "project", "openproject"];

    pub fn id(self) -> &'static str {
        match self {
            SourceFilter::All => "all",
            SourceFilter::Jira => "jira",
            SourceFilter::GitHub => "github",
            SourceFilter::GitHubProject => "project",
            SourceFilter::OpenProject => "openproject",
        }
    }

    pub fn from_id(id: &str) -> Option<SourceFilter> {
        [
            SourceFilter::All,
            SourceFilter::Jira,
            SourceFilter::GitHub,
            SourceFilter::GitHubProject,
            SourceFilter::OpenProject,
        ]
        .into_iter()
        .find(|f| f.id() == id)
    }

    pub fn matches(self, source: Source) -> bool {
        match self {
            SourceFilter::All => true,
            SourceFilter::Jira => source == Source::Jira,
            SourceFilter::GitHub => source == Source::GitHub,
            SourceFilter::GitHubProject => source == Source::GitHubProject,
            SourceFilter::OpenProject => source == Source::OpenProject,
        }
    }
}

/// An inbox entry: a Jira ticket or a GitHub pull request.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Internal ID, e.g. `bau142`.
    #[serde(default)]
    pub id: String,
    pub kind: Kind,
    pub source: Source,
    /// Visible key: `BAU-142` or `#87`.
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// The description as formatted Jira text (ADF); `None` = only [`Item::description`] exists
    /// (pull requests, an edited description).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description_rich: Option<crate::adf::Doc>,
    pub reason: ReasonKind,
    /// The reason line as code and parameters. `None` = only [`Item::reason_text`] is set; that old
    /// plain-text form is read as is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_msg: Option<cockpit_i18n::Msg>,
    /// The reason line as plain text, the old form that is still read. New entries leave it empty
    /// and use [`Item::reason_msg`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason_text: String,
    /// The time as plain text, the old form that is still read (such as "five minutes ago").
    /// New entries leave it empty and use [`Item::updated_ms`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub time: String,
    pub scope: Scope,
    pub owner: Person,
    /// Only relevant for tickets.
    #[serde(default)]
    pub status: TicketStatus,
    /// Only relevant for tickets.
    #[serde(default)]
    pub priority: Priority,
    #[serde(default)]
    pub branch: Option<String>,
    #[serde(default)]
    pub pr: Option<PrRef>,
    /// The note of the agent as plain text, the old form that is still read. New notes are in
    /// [`Item::agent_note_msg`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_note: Option<String>,
    /// Note from the agent as code and parameters (e.g. "Implemented by the agent · tests passed").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_note_msg: Option<cockpit_i18n::Msg>,
    #[serde(default)]
    pub comments: Vec<Comment>,
    /// Done – needs no attention any more.
    #[serde(default)]
    pub read: bool,
    /// Due date as a day (`2026-11-09`), for tickets only.
    #[serde(default)]
    pub due: Option<String>,
    /// The repo (`owner/name`) of a pull request; empty for tickets.
    #[serde(default)]
    pub repo: Option<String>,
    /// Labels of the service (Jira labels, GitHub labels).
    #[serde(default)]
    pub labels: Vec<String>,
    /// Jira only: the sprint the ticket is in (the active one if it is in several).
    /// `None` = no sprint (backlog) or no sprint data.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprint: Option<Sprint>,
    /// Jira only: the issue type (`Bug`, `Story` …), `None` = unknown. Gives `{type}` of a branch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue_type: Option<String>,
    /// Jira only: who reported the ticket (display name; `Du` for me), `None` = unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reporter: Option<String>,
    /// Jira only: I watch the ticket.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub watching: bool,
    /// Jira only: the team of the ticket (Atlassian „Team“ field). `None` = no team, or not loaded
    /// (no such field on the site).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub team: Option<TeamRef>,
    /// Last activity (milliseconds since 1970), `None` = unknown. The service's update time; an
    /// action of Cockpit that touches the entry moves it to that moment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_ms: Option<u64>,
    /// Where the entry lives at its service (`https://acme.atlassian.net/browse/BAU-142`,
    /// the pull request page). `None` = not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Jira only: fields and attachments beyond the description. `None` = not loaded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<crate::details::Details>,
    /// GitHub Projects only: where the ticket sits in its project (IDs for writing, the values
    /// of the project fields, linked pull requests, parent and sub-issues).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<crate::project::ProjectItem>,
    /// People the ticket is assigned to besides the owner (GitHub allows several), in the name
    /// shown in lists (`Du` for me). Empty = at most the owner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub co_assignees: Vec<String>,
    /// Milestone of an issue, `None` = none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub milestone: Option<String>,
    /// OpenProject only: the project the work package belongs to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub open_project: Option<OpenProjectRef>,
}

/// The OpenProject project of a work package: its identifier (the readable short name in
/// addresses, such as `demo-project`) and its name.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct OpenProjectRef {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// The team of a ticket: the Atlassian team's ID (a UUID) and its name.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TeamRef {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
}

impl TeamRef {
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
        }
    }
}

/// State of a Jira sprint.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SprintState {
    Active,
    Closed,
    Future,
}

impl SprintState {
    /// Reads Jira's `state` (any case); unknown values give `None`.
    pub fn parse(text: &str) -> Option<SprintState> {
        match text.trim().to_lowercase().as_str() {
            "active" => Some(SprintState::Active),
            "closed" => Some(SprintState::Closed),
            "future" => Some(SprintState::Future),
            _ => None,
        }
    }
}

/// The sprint of a ticket as the sync delivers it.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Sprint {
    /// The service's ID of the sprint (Jira: its number as text), empty = unknown. Moving a
    /// ticket needs it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default)]
    pub name: String,
    pub state: SprintState,
    /// Start and end as Jira writes them (ISO timestamp), empty = unknown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub start: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub end: String,
}

impl Sprint {
    /// Jira's number of the sprint, if the ID is one (digits, not zero). Moving a ticket sends
    /// this number; a sprint without it cannot be a target.
    pub fn jira_id(&self) -> Option<u64> {
        let id = self.id.trim();
        if id.is_empty() || !id.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        id.parse().ok().filter(|n| *n > 0)
    }

    /// Is the sprint still open (active or planned)? A ticket whose only sprint is closed
    /// stands in the backlog.
    pub fn is_open(&self) -> bool {
        self.state != SprintState::Closed
    }
}

impl Item {
    /// The open sprint the ticket stands in; `None` = the backlog.
    pub fn open_sprint(&self) -> Option<&Sprint> {
        self.sprint.as_ref().filter(|s| s.is_open())
    }

    /// Sets why the entry needs attention: the kind and the message.
    pub fn set_reason(&mut self, reason: ReasonKind, msg: cockpit_i18n::Msg) {
        self.reason = reason;
        self.reason_msg = Some(msg);
        self.reason_text.clear();
    }

    /// The reason line: the message, or for an older entry its stored text.
    pub fn reason_line(&self) -> cockpit_i18n::Msg {
        self.reason_msg
            .clone()
            .unwrap_or_else(|| cockpit_i18n::Msg::raw(self.reason_text.clone()))
    }

    /// Sets the note of the agent.
    pub fn set_note(&mut self, msg: cockpit_i18n::Msg) {
        self.agent_note = None;
        self.agent_note_msg = Some(msg);
    }

    /// The note in `lang`: the message, or for a note of older data its stored text.
    pub fn agent_note_in(&self, lang: cockpit_i18n::Lang) -> Option<String> {
        let stored = self.agent_note.as_deref().unwrap_or_default();
        match &self.agent_note_msg {
            Some(m) => Some(m.render_or(lang, stored)),
            None => self.agent_note.clone(),
        }
    }

    /// Removes the note of the agent.
    pub fn clear_note(&mut self) {
        self.agent_note = None;
        self.agent_note_msg = None;
    }

    /// Link to the entry at its service: the address the sync stored, for a pull request of a known
    /// repo otherwise its github.com page. Only `http(s)` addresses; `None` = no link.
    pub fn web_url(&self) -> Option<String> {
        if let Some(u) = self.url.as_deref().and_then(crate::adf::safe_url) {
            return Some(u.to_string());
        }
        match (&self.kind, &self.pr) {
            (Kind::PullRequest, Some(pr)) => pr.github_url(),
            _ => None,
        }
    }

    pub fn is_ticket(&self) -> bool {
        self.kind == Kind::Ticket
    }

    /// The project of a Jira or OpenProject ticket: for Jira the part of the key before the
    /// hyphen (`BAU-142` → `BAU`), for OpenProject the identifier of its project. Pull requests
    /// and other entries have none.
    ///
    /// ```
    /// use cockpit_core::demo;
    /// let ws = demo::workspace();
    /// assert_eq!(ws.item_by_key("BAU-142").unwrap().project(), Some("BAU"));
    /// assert_eq!(ws.item_by_key("#87").unwrap().project(), None);
    /// ```
    pub fn project(&self) -> Option<&str> {
        match self.source {
            Source::Jira => self
                .key
                .split_once('-')
                .map(|(p, _)| p)
                .filter(|p| is_project_key(p)),
            Source::OpenProject => self
                .open_project
                .as_ref()
                .map(|p| p.id.as_str())
                .filter(|p| !p.is_empty()),
            Source::GitHub | Source::GitHubProject => None,
        }
    }

    /// The last status label supplied by Jira or OpenProject.
    pub fn source_status_from_details(&self) -> Option<&str> {
        use crate::details::DetailValue;
        let field = self
            .details
            .as_ref()?
            .fields
            .iter()
            .find(|f| f.id == "status")?;
        match &field.value {
            DetailValue::Text(name) if !name.trim().is_empty() => Some(name),
            _ => None,
        }
    }

    /// The Jira project this entry belongs to: for a ticket its own ([`Item::project`]); for a
    /// pull request the project of the first ticket key in its branch name or title
    /// (`feature/bau-142-x` → `BAU`), `None` if there is none.
    pub fn ticket_project(&self) -> Option<String> {
        if self.kind == Kind::Ticket {
            return self.project().map(str::to_string);
        }
        let branch = self.branch.as_deref().unwrap_or_default();
        [branch, self.title.as_str()].iter().find_map(|text| {
            crate::link::ticket_keys(text)
                .first()
                .and_then(|k| k.split_once('-'))
                .map(|(p, _)| p.to_string())
                .filter(|p| is_project_key(p))
        })
    }

    /// Does the entry belong to me (assigned, own, review requested), as opposed to the team?
    pub fn is_mine(&self) -> bool {
        self.scope == Scope::Mine
    }

    /// The key as shown in lists: `BAU-142` for tickets; for pull requests `acme/app#87`
    /// (with the repo, because `#87` alone can exist in two repos), or `#87` if the repo is unknown.
    pub fn display_key(&self) -> String {
        match &self.pr {
            Some(p) if self.kind == Kind::PullRequest && !p.repo.is_empty() => p.key().to_string(),
            _ => self.key.clone(),
        }
    }

    /// Does a run belong to this entry? A run is named after the ticket key; a follow-up job
    /// on a pull request without ticket after the pull request including its repo
    /// (`acme/app#87`), because `#87` alone could be any repo's.
    pub fn matches_run_key(&self, run_key: &str) -> bool {
        self.key == run_key
            || (self.kind == Kind::PullRequest
                && self.pr.as_ref().is_some_and(|p| {
                    PrKey::parse(run_key).is_some_and(|k| !k.repo.is_empty() && k.same(&p.key()))
                }))
    }

    /// The provider's board or project identifier for a ticket.
    pub fn board_id(&self) -> Option<&str> {
        if !self.is_ticket() {
            return None;
        }
        self.project
            .as_ref()
            .map(|project| project.project_id.as_str())
            .filter(|id| !id.is_empty())
            .or_else(|| self.project())
    }

    /// The status for filters: for tickets their own, for pull requests the one the pull
    /// request suggests (merged → Done, review requested → Review, otherwise In progress).
    pub fn effective_status(&self) -> TicketStatus {
        match (&self.kind, &self.pr) {
            (Kind::PullRequest, Some(pr)) => pr.target_status(),
            _ => self.status,
        }
    }
}

/// Is this a usable project name for the planning view: a Jira key or an OpenProject identifier
/// (`demo-project`)? A letter first, then letters, digits, `_` or `-`.
pub fn is_project_id(id: &str) -> bool {
    id.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Is this a valid Jira project key? A letter first, then letters, digits
/// or `_`. This way nothing slips into a JQL query.
pub fn is_project_key(key: &str) -> bool {
    key.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests;

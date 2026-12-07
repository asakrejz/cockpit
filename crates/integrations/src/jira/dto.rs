//! Responses of the Jira Cloud REST API v3 – only the fields the cockpit needs.

use serde::Deserialize;
use serde_json::Value;

/// `GET /rest/api/3/myself`
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Myself {
    pub account_id: String,
    #[serde(default)]
    pub display_name: Option<String>,
}

/// One entry of `GET /rest/api/3/user/assignable/search`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignableUser {
    pub account_id: String,
    #[serde(default)]
    pub display_name: String,
    /// Missing means active.
    #[serde(default = "yes")]
    pub active: bool,
    /// `atlassian` for people, `app` or `customer` for the rest.
    #[serde(default)]
    pub account_type: Option<String>,
}

fn yes() -> bool {
    true
}

/// `GET /rest/api/3/issue/{key}/transitions`
#[derive(Debug, Clone, Deserialize)]
pub struct TransitionList {
    #[serde(default)]
    pub transitions: Vec<Transition>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Transition {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// The status the transition leads to.
    pub to: Status,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JiraUser {
    pub account_id: String,
    #[serde(default)]
    pub display_name: String,
}

/// `GET /rest/api/3/search/jql`
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    #[serde(default)]
    pub issues: Vec<Issue>,
    /// Token for the next page; missing on the last one.
    #[serde(default)]
    pub next_page_token: Option<String>,
    /// With `expand=names`: the display name of every field ID.
    #[serde(default)]
    pub names: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Issue {
    pub key: String,
    pub fields: Fields,
    /// The field names of the search this issue came from (`expand=names`); filled by the
    /// client, not part of the issue in Jira's answer.
    #[serde(skip)]
    pub names: std::sync::Arc<std::collections::HashMap<String, String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Fields {
    #[serde(default)]
    pub summary: String,
    /// ADF tree or `null`.
    #[serde(default)]
    pub description: Value,
    pub status: Status,
    #[serde(default)]
    pub assignee: Option<JiraUser>,
    #[serde(default)]
    pub reporter: Option<JiraUser>,
    #[serde(default)]
    pub updated: String,
    /// Due date as a day (`2026-11-09`).
    #[serde(default)]
    pub duedate: Option<String>,
    #[serde(default)]
    pub labels: Vec<String>,
    /// `Bug`, `Story`, `Task` …
    #[serde(default)]
    pub issuetype: Option<IssueType>,
    /// `Highest` … `Lowest` (names differ per site).
    #[serde(default)]
    pub priority: Option<PriorityName>,
    /// Do I watch the ticket (`fields.watches.isWatching`).
    #[serde(default)]
    pub watches: Option<Watches>,
    /// All other fields, among them the sprint field of the site (its ID differs per site).
    #[serde(flatten)]
    pub extra: serde_json::Map<String, Value>,
}

/// The priority of a ticket, by name.
#[derive(Debug, Clone, Deserialize)]
pub struct PriorityName {
    #[serde(default)]
    pub name: String,
}

/// The watch state of a ticket.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Watches {
    #[serde(default)]
    pub is_watching: bool,
}

/// The issue type of a ticket.
#[derive(Debug, Clone, Deserialize)]
pub struct IssueType {
    #[serde(default)]
    pub name: String,
}

/// `GET /rest/api/3/field` – one field (only what finding the sprint and team fields needs).
#[derive(Debug, Clone, Deserialize)]
pub struct FieldInfo {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub schema: Option<FieldSchema>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FieldSchema {
    /// `com.pyxis.greenhopper.jira:gh-sprint` for the sprint field, `com.atlassian.teams:rm-teams-custom-field-team`
    /// (older sites: `…:atlassian-team`) for the team field.
    #[serde(default)]
    pub custom: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status_category: Option<StatusCategory>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StatusCategory {
    /// `new`, `indeterminate` or `done`
    #[serde(default)]
    pub key: String,
}

/// `GET /rest/api/3/project/search` – one page of projects.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectPage {
    #[serde(default)]
    pub values: Vec<Project>,
    /// If the field is missing, the page counts as the last one.
    #[serde(default = "default_true")]
    pub is_last: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct Project {
    pub key: String,
    #[serde(default)]
    pub name: String,
}

/// `GET /rest/api/3/issue/{key}/comment`
#[derive(Debug, Clone, Deserialize)]
pub struct CommentPage {
    #[serde(default)]
    pub comments: Vec<JiraComment>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JiraComment {
    pub author: JiraUser,
    #[serde(default)]
    pub body: Value,
    #[serde(default)]
    pub created: String,
}

/// A page of `GET /rest/agile/1.0/board?projectKeyOrId=…`.
#[derive(Debug, Clone, Deserialize)]
pub struct BoardPage {
    #[serde(default)]
    pub values: Vec<Board>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Board {
    pub id: u64,
}

/// A page of `GET /rest/agile/1.0/board/{id}/sprint`.
#[derive(Debug, Clone, Deserialize)]
pub struct SprintPage {
    #[serde(default)]
    pub values: Vec<AgileSprint>,
}

/// A sprint as the Agile API lists it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgileSprint {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
}

/// `GET /rest/api/3/issue/{key}/editmeta`: the fields the key may edit on this ticket. Only the
/// priority is read.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct EditMeta {
    #[serde(default)]
    pub fields: EditFields,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct EditFields {
    /// Missing: the priority cannot be edited on this ticket.
    #[serde(default)]
    pub priority: Option<EditField>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditField {
    #[serde(default)]
    pub allowed_values: Vec<AllowedValue>,
}

/// One value an edit field allows (a priority: its ID on the site and its name).
#[derive(Debug, Clone, Deserialize)]
pub struct AllowedValue {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

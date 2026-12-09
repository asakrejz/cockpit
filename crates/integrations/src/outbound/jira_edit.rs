//! Edits of a Jira ticket: assignee, priority, title and description. The [`JiraEdit`], the
//! requests and the pure choices of the calls. The client (`JiraClient::edit`) sends them.

use cockpit_core::Priority;
use serde_json::{Value, json};

use super::Request;
use crate::jira::dto::{AllowedValue, AssignableUser};
use crate::jira::text_to_adf;

/// One edit of a Jira ticket.
#[derive(Clone, Debug, PartialEq)]
pub enum JiraEdit {
    Assign(JiraAssignee),
    Priority(Priority),
    /// The fields that changed; `None` leaves the field as it is in Jira, so an unchanged
    /// description keeps its formatting.
    Fields {
        summary: Option<String>,
        description: Option<String>,
    },
}

/// Who a Jira ticket goes to. Cockpit does not store Jira account IDs: the client finds the
/// account when it sends the call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JiraAssignee {
    /// The holder of the key (`GET /rest/api/3/myself`).
    Me,
    /// Unassigned.
    Nobody,
    /// The one person with exactly the display name `name` among the people Jira lets tickets
    /// of `project` be assigned to.
    Named { name: String, project: String },
}

/// Sets the assignee to the account `account` (`None`: unassigned).
pub fn jira_assignee_request(key: &str, account: Option<&str>) -> Request {
    Request {
        method: "PUT",
        path: format!("/rest/api/3/issue/{key}/assignee"),
        body: Some(json!({ "accountId": account })),
    }
}

/// Sets the priority by its ID on the site (names differ between sites, IDs do not change).
pub fn jira_priority_request(key: &str, id: &str) -> Request {
    Request {
        method: "PUT",
        path: format!("/rest/api/3/issue/{key}"),
        body: Some(json!({ "fields": { "priority": { "id": id } } })),
    }
}

/// Sets title and description, only those given. The description goes out as ADF; an empty
/// one empties the field.
pub fn jira_fields_request(key: &str, summary: Option<&str>, description: Option<&str>) -> Request {
    let mut fields = serde_json::Map::new();
    if let Some(s) = summary {
        fields.insert("summary".into(), json!(s));
    }
    if let Some(d) = description {
        let value = if d.trim().is_empty() {
            Value::Null
        } else {
            text_to_adf(d)
        };
        fields.insert("description".into(), value);
    }
    Request {
        method: "PUT",
        path: format!("/rest/api/3/issue/{key}"),
        body: Some(json!({ "fields": fields })),
    }
}

/// The priority among those Jira allows for the ticket (`editmeta`) that means `target`: the
/// first one in Jira's order whose name maps to it (see `jira::priority_of`). A name
/// `priority_of` does not know counts as medium there, so for medium a known name ("Medium")
/// comes before such a name.
pub fn choose_priority(allowed: &[AllowedValue], target: Priority) -> Option<&AllowedValue> {
    let means = |v: &&AllowedValue| crate::jira::priority_of(&v.name) == target;
    let known = |v: &&AllowedValue| {
        crate::jira::priority_of(&v.name) != Priority::Medium
            || v.name.trim().eq_ignore_ascii_case("medium")
    };
    allowed
        .iter()
        .filter(means)
        .find(known)
        .or_else(|| allowed.iter().find(means))
}

/// Why no account fits a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoAccount {
    None,
    Several,
}

/// The account of the one person whose display name is exactly `name` (spaces at the ends do
/// not count). No one or several: no account, Cockpit does not guess.
pub fn choose_account<'a>(users: &'a [AssignableUser], name: &str) -> Result<&'a str, NoAccount> {
    let name = name.trim();
    let mut hits = users.iter().filter(|u| u.display_name.trim() == name);
    match (hits.next(), hits.next()) {
        (Some(u), None) => Ok(&u.account_id),
        (None, _) => Err(NoAccount::None),
        (Some(_), Some(_)) => Err(NoAccount::Several),
    }
}

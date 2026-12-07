//! Edits of a synced Jira ticket that go to Jira: assignee, priority, title and description.
//! [`plan`] decides the [`JiraEdit`]; the requests and the pure choices of the calls are here
//! too. The client (`JiraClient::edit`) sends them.

use cockpit_core::{Action, Priority, Source, Workspace};
use serde_json::{Value, json};

use super::{Outbound, PlanError, Request, Targets};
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

/// The call for an edit of a synced Jira ticket. `None`: the action is not one of these edits
/// on a synced Jira ticket with Jira set up (the caller goes on).
pub(super) fn plan(
    before: &Workspace,
    action: &Action,
    targets: &Targets,
) -> Option<Result<Option<Outbound>, PlanError>> {
    let id = match action {
        Action::EditTicket { item, .. }
        | Action::AssignTicket { item, .. }
        | Action::SetPriority { item, .. } => item,
        _ => return None,
    };
    let item = before
        .item(id)
        .filter(|i| i.source == Source::Jira && i.is_ticket() && targets.jira)
        .filter(|i| before.sync.is_synced(&i.id))?;
    let edit = match action {
        Action::EditTicket {
            title, description, ..
        } => {
            let (title, description) = (title.trim(), description.trim());
            let summary = (title != item.title).then(|| title.to_string());
            let description = (description != item.description).then(|| description.to_string());
            if summary.is_none() && description.is_none() {
                return Some(Ok(None));
            }
            JiraEdit::Fields {
                summary,
                description,
            }
        }
        Action::AssignTicket { person, .. } => JiraEdit::Assign(if person.me {
            JiraAssignee::Me
        } else if person.nobody {
            JiraAssignee::Nobody
        } else {
            let name = person.name.trim().to_string();
            let Some(project) = item.project() else {
                return Some(Err(PlanError(cockpit_i18n::msg!(
                    IntegrationsJiraEditNoAccount,
                    name = name,
                    key = &item.key
                ))));
            };
            JiraAssignee::Named {
                name,
                project: project.to_string(),
            }
        }),
        Action::SetPriority { priority, .. } => JiraEdit::Priority(*priority),
        _ => return None,
    };
    Some(Ok(Some(Outbound::JiraEdit {
        key: item.key.clone(),
        edit,
    })))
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

//! The changes of a work package: status, assignee, priority, version, title and description,
//! and comments. Each is one `PATCH /api/v3/work_packages/{id}` against the content OpenProject
//! last showed (`lockVersion`), or one comment on the activities of the work package. What the
//! key's user may do is up to OpenProject: a refusal comes back with its own reason.

use cockpit_core::{Priority, TicketStatus};
use cockpit_i18n::msg;
use reqwest::StatusCode;
use serde_json::{Value, json};

use super::{OpenProjectClient, path_part};
use crate::Error;
use crate::http::{error_from, now_s};
use crate::openproject::dto::{Principal, WorkPackage};
use crate::openproject::map::item_key;
use crate::openproject::requests::{
    comment_body, fields_change, link_change, version_change, with_lock,
};
use crate::openproject::schema::{Form, choose_principal, choose_priority, choose_status};
use crate::outbound::NoAccount;
use crate::tickets::{OpenProjectAssignee, OpenProjectCall};

/// How a write failed: a `409` means that somebody changed the work package after it was read,
/// which a second try on fresh content may cure; anything else does not change by trying again.
pub(super) enum Failed {
    Conflict(Error),
    Other(Error),
}

impl Failed {
    pub(super) fn into_error(self) -> Error {
        match self {
            Failed::Conflict(e) | Failed::Other(e) => e,
        }
    }
}

/// What OpenProject says about a refusal: the messages of the single violations when it lists
/// them (`_embedded.errors`), otherwise its own message. Shortened.
fn reason(body: &str) -> String {
    let Ok(json) = serde_json::from_str::<Value>(body) else {
        return String::new();
    };
    let details: Vec<&str> = json["_embedded"]["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e["message"].as_str())
        .collect();
    let text = if details.is_empty() {
        json["message"].as_str().unwrap_or_default().to_string()
    } else {
        details.join(" ")
    };
    text.chars().take(240).collect()
}

impl OpenProjectClient {
    /// Sends a write and keeps what a refusal says. A `403` carries OpenProject's own message
    /// (the missing right), so it is shown instead of a bare "no permission".
    pub(super) async fn exchange(&self, req: reqwest::RequestBuilder) -> Result<String, Failed> {
        let key = self.key.expose();
        let network = |e: reqwest::Error| {
            Failed::Other(Error::Network(e.without_url().to_string()).without_key(key))
        };
        let resp = req.send().await.map_err(network)?;
        let status = resp.status();
        let headers = resp.headers().clone();
        let text = resp.text().await.map_err(network)?;
        if status.is_success() {
            return Ok(text);
        }
        let said = reason(&text);
        let error = |e: Error| e.without_key(key);
        Err(match status {
            StatusCode::CONFLICT => Failed::Conflict(error(Error::Rejected(said))),
            StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY => {
                Failed::Other(error(Error::Rejected(said)))
            }
            StatusCode::FORBIDDEN if !said.is_empty() => {
                Failed::Other(error(Error::Rejected(said)))
            }
            _ => Failed::Other(error(error_from(status, &headers, &text, now_s()))),
        })
    }

    /// Executes an outward call of the OpenProject module.
    pub async fn execute(&self, call: &OpenProjectCall) -> Result<(), Error> {
        match call {
            OpenProjectCall::Comment { id, text } => self.comment(*id, text).await,
            OpenProjectCall::Status {
                id,
                project,
                status,
            } => self.status_set(*id, project.as_deref(), *status).await,
            OpenProjectCall::Version { id, version } => {
                self.update(*id, version_change(*version)).await
            }
            OpenProjectCall::Assign { id, who } => self.assign(*id, who).await,
            OpenProjectCall::Priority { id, priority } => self.priority_set(*id, *priority).await,
            OpenProjectCall::Fields {
                id,
                subject,
                description,
            } => {
                self.update(
                    *id,
                    fields_change(subject.as_deref(), description.as_deref()),
                )
                .await
            }
        }
    }

    /// Applies `change` to the work package: the content is read for its `lockVersion`, then
    /// patched. A conflict means somebody was faster, so the content is read again and the
    /// change sent once more; a second conflict, like any other refusal, ends with OpenProject's
    /// reason.
    async fn update(&self, id: u64, change: Value) -> Result<(), Error> {
        let path = format!("/work_packages/{id}");
        let mut result = Ok(());
        for _ in 0..2 {
            let current: WorkPackage = self.read_json(self.get(&path)).await?;
            let body = with_lock(change.clone(), current.lock_version);
            let sent = self
                .exchange(self.request(reqwest::Method::PATCH, &path).json(&body))
                .await;
            match sent {
                Ok(_) => return Ok(()),
                Err(Failed::Conflict(e)) => result = Err(e),
                Err(Failed::Other(e)) => return Err(e),
            }
        }
        result
    }

    /// What the form of the work package allows right now (`POST …/form` checks and changes
    /// nothing).
    async fn form(&self, id: u64) -> Result<Form, Error> {
        self.read_json(
            self.request(reqwest::Method::POST, &format!("/work_packages/{id}/form"))
                .json(&json!({})),
        )
        .await
    }

    async fn comment(&self, id: u64, text: &str) -> Result<(), Error> {
        let path = format!("/work_packages/{id}/activities");
        self.exchange(
            self.request(reqwest::Method::POST, &path)
                .json(&comment_body(text)),
        )
        .await
        .map(|_| ())
        .map_err(Failed::into_error)
    }

    /// Moves the work package to the status that means `target` among those its workflow
    /// allows from where it is ([`choose_status`]).
    async fn status_set(
        &self,
        id: u64,
        project: Option<&str>,
        target: TicketStatus,
    ) -> Result<(), Error> {
        let form = self.form(id).await?;
        let statuses = self.statuses().await?;
        let allowed = form.allowed("status");
        let rules = self.status_overrides(project.unwrap_or_default());
        let chosen = choose_status(&allowed, &statuses, target, rules).ok_or_else(|| {
            Error::Coded(msg!(
                IntegrationsOpenprojectNoStatus,
                key = item_key(id),
                name = target.name_msg()
            ))
        })?;
        self.update(id, link_change("status", Some(&chosen.href)))
            .await
    }

    async fn priority_set(&self, id: u64, target: Priority) -> Result<(), Error> {
        let form = self.form(id).await?;
        let allowed = form.allowed("priority");
        let chosen = choose_priority(&allowed, target).ok_or_else(|| {
            Error::Coded(msg!(
                IntegrationsOpenprojectNoPriority,
                name = target.name_msg(),
                key = item_key(id)
            ))
        })?;
        self.update(id, link_change("priority", Some(&chosen.href)))
            .await
    }

    /// Sets the assignee. A named person is looked up among those the project lets work packages
    /// be assigned to; exactly one must carry the name, otherwise nothing is sent.
    async fn assign(&self, id: u64, who: &OpenProjectAssignee) -> Result<(), Error> {
        let href = match who {
            OpenProjectAssignee::Me => Some(format!("/api/v3/users/{}", self.me().await?.id)),
            OpenProjectAssignee::Nobody => None,
            OpenProjectAssignee::Named { name, project } => {
                let people = self.available_assignees(project).await?;
                match choose_principal(&people, name) {
                    Ok(p) => Some(p.href()),
                    Err(NoAccount::None) => {
                        return Err(Error::Coded(msg!(
                            IntegrationsOpenprojectNoAssignee,
                            name = name,
                            key = item_key(id)
                        )));
                    }
                    Err(NoAccount::Several) => {
                        return Err(Error::Coded(msg!(
                            IntegrationsOpenprojectSeveralAssignees,
                            name = name,
                            key = item_key(id)
                        )));
                    }
                }
            }
        };
        self.update(id, link_change("assignee", href.as_deref()))
            .await
    }

    /// The people and groups work packages of the project can be assigned to. Read only.
    pub(super) async fn available_assignees(&self, project: &str) -> Result<Vec<Principal>, Error> {
        let path = format!("/projects/{}/available_assignees", path_part(project)?);
        Ok(self.collect(&path, None, None, 1000).await?.0)
    }
}

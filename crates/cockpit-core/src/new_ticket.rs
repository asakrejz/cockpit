//! A new ticket: what the person asks for ([`NewTicket`]) and what the provider answered when it
//! was created ([`CreatedTicket`]). The same shapes serve every ticket provider; which parts of a
//! [`NewTicket`] a provider takes is described by [`crate::Creation`].

use serde::{Deserialize, Serialize};

use crate::model::{OpenProjectRef, Person, PrKey, Priority, Sprint, TicketStatus};
use crate::project::CreatedIssue;

mod fields;
pub use fields::*;

mod start;
pub use start::ticket_project_label;

/// What a new ticket is made of. The provider decides what it needs (see [`crate::Creation`]); a
/// part it does not take must stay empty, and applying the action refuses it otherwise.
///
/// Old stored and sent forms (`CreateJiraTicket`, `CreateIssue`) read through the aliases
/// `summary`, `body` and `sprint`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct NewTicket {
    /// The provider the ticket goes to. The backend fills it in with the active provider and
    /// refuses another one; without it applying the action needs the backend.
    #[serde(default)]
    pub provider: Option<crate::TicketProvider>,
    /// Where the ticket goes: Jira's project key (`BAU`) or the node ID of a GitHub project.
    pub project: String,
    /// The issue type by the name the provider lists it.
    #[serde(default)]
    pub issue_type: Option<String>,
    #[serde(alias = "summary")]
    pub title: String,
    #[serde(default, alias = "body")]
    pub description: String,
    /// The column or status the ticket starts in; `None` leaves it to the provider.
    #[serde(default)]
    pub status: Option<TicketStatus>,
    /// The sprint the ticket starts in; `None` leaves it in the backlog.
    #[serde(default, alias = "sprint")]
    pub iteration: Option<Sprint>,
    #[serde(default)]
    pub assignee: Option<Person>,
    #[serde(default)]
    pub priority: Option<Priority>,
    /// Further fields the project requires for this issue type.
    #[serde(default)]
    pub fields: Vec<RequiredFieldValue>,
    /// `owner/name` of the repository the issue is created in, where the provider needs one.
    #[serde(default)]
    pub repo: Option<String>,
    /// The review the ticket was created from, linked only in Cockpit after confirmation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_pr: Option<PrKey>,
    /// The provider's answer. Filled in by the backend after the provider has answered; a value
    /// sent by the browser is dropped.
    #[serde(default)]
    pub created: Option<CreatedTicket>,
}

/// What the provider answered when it created a ticket, in the shape of its module.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(untagged)]
pub enum CreatedTicket {
    /// First of the variants: its `project` is what tells its answer from a Jira one when a
    /// stored answer is read back.
    OpenProject(CreatedOpenProjectTicket),
    Jira(CreatedJiraTicket),
    GitHubIssue(CreatedIssue),
}

impl NewTicket {
    /// The same ticket with a made-up answer of its provider. The backend applies it on a copy
    /// first, so every rule runs before the provider is asked; the real answer replaces it.
    /// `None` while the request does not say which provider it is for.
    pub fn with_trial_answer(&self) -> Option<NewTicket> {
        let created = match self.provider? {
            crate::TicketProvider::Jira => CreatedTicket::Jira(CreatedJiraTicket {
                id: "cockpit-trial-new-ticket".into(),
                key: format!("{}-0", self.project.trim()),
                url: String::new(),
            }),
            crate::TicketProvider::GitHubProjects => CreatedTicket::GitHubIssue(CreatedIssue {
                repo: self.repo.clone().unwrap_or_default().trim().to_string(),
                number: u32::MAX,
                content_id: "I_trial".into(),
                item_id: "PVTI_trial".into(),
                url: String::new(),
            }),
            crate::TicketProvider::OpenProject => {
                CreatedTicket::OpenProject(CreatedOpenProjectTicket {
                    id: "cockpit-trial-new-ticket".into(),
                    key: "OP-0".into(),
                    url: String::new(),
                    project: OpenProjectRef {
                        id: self.project.trim().to_string(),
                        name: String::new(),
                    },
                })
            }
        };
        Some(NewTicket {
            created: Some(created),
            ..self.clone()
        })
    }
}

impl CreatedTicket {
    /// The ID and the key of the entry the answer creates.
    pub fn item(&self) -> (String, String) {
        match self {
            CreatedTicket::OpenProject(c) => (c.id.clone(), c.key.clone()),
            CreatedTicket::Jira(c) => (c.id.clone(), c.key.clone()),
            CreatedTicket::GitHubIssue(c) => (
                crate::project::issue_id(&c.repo, c.number),
                crate::project::issue_key(&c.repo, c.number),
            ),
        }
    }
}

/// What the backend books after Jira has created a ticket.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CreatedJiraTicket {
    /// The internal ID of the entry, by the same rule the sync uses for Jira tickets, so the next
    /// sync finds the entry instead of adding a second one.
    pub id: String,
    /// The key Jira gave the ticket (`BAU-151`).
    pub key: String,
    /// The page of the ticket in Jira; empty if the site is not known.
    #[serde(default)]
    pub url: String,
}

/// What the backend books after OpenProject has created a work package.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct CreatedOpenProjectTicket {
    /// The internal ID of the entry, by the same rule the sync uses for work packages.
    pub id: String,
    /// The key of the work package (`OP-151`).
    pub key: String,
    /// The page of the work package in OpenProject.
    #[serde(default)]
    pub url: String,
    /// The project it was created in, as the entries of the sync name it.
    pub project: OpenProjectRef,
}

/// May a ticket with this key belong to `project`? The key is `<PROJECT>-<number>`, the project
/// without regard to case.
///
/// ```
/// use cockpit_core::new_ticket::key_in_project;
/// assert!(key_in_project("BAU-151", "bau"));
/// assert!(!key_in_project("WEB-3", "BAU"));
/// assert!(!key_in_project("BAU-", "BAU"));
/// assert!(!key_in_project("BAU-1x", "BAU"));
/// ```
pub fn key_in_project(key: &str, project: &str) -> bool {
    key.split_once('-').is_some_and(|(p, n)| {
        p.eq_ignore_ascii_case(project) && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
    })
}

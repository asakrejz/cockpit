//! A new Jira ticket: what Jira answered when it was created.

use serde::{Deserialize, Serialize};

mod fields;
pub use fields::*;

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

/// May a ticket with this key belong to `project`? The key is `<PROJECT>-<number>`, the project
/// without regard to case.
///
/// ```
/// use cockpit_core::jira_ticket::key_in_project;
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

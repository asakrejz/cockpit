//! A new Jira ticket: the issue types a project offers (read only) and the call that creates the
//! ticket (`POST /rest/api/3/issue`, scope `write:jira-work`).

use cockpit_core::CreatedJiraTicket;
use cockpit_core::api::JiraIssueType;
use cockpit_i18n::msg;
use serde::Deserialize;
use serde_json::{Value, json};

use super::JiraClient;
use crate::jira::adf::text_to_adf;
use crate::{Error, text};

/// `GET /rest/api/3/project/{key}`: only the issue types are read.
#[derive(Debug, Deserialize)]
struct ProjectTypes {
    #[serde(default, rename = "issueTypes")]
    issue_types: Vec<IssueTypeDto>,
}

#[derive(Debug, Deserialize)]
struct IssueTypeDto {
    id: String,
    name: String,
    #[serde(default)]
    subtask: bool,
}

/// The answer to `POST /rest/api/3/issue`.
#[derive(Debug, Deserialize)]
struct Created {
    key: String,
}

fn bad_key(project: &str) -> Error {
    Error::Coded(msg!(IntegrationsJiraBadProjectKey, project = project))
}

/// The body that creates a ticket: project by key, issue type by name, the summary and, if not
/// empty, the description as ADF.
pub fn create_ticket_body(
    project: &str,
    issue_type: &str,
    summary: &str,
    description: &str,
) -> Value {
    let mut fields = json!({
        "project": { "key": project },
        "issuetype": { "name": issue_type },
        "summary": summary,
    });
    if !description.trim().is_empty() {
        fields["description"] = text_to_adf(description.trim());
    }
    json!({ "fields": fields })
}

impl JiraClient {
    /// The issue types a new ticket of `project` can have, in Jira's order. Sub-tasks are left
    /// out (they need a parent), and every name appears once. Read only.
    pub async fn issue_types(&self, project: &str) -> Result<Vec<JiraIssueType>, Error> {
        if !cockpit_core::is_project_key(project) {
            return Err(bad_key(project));
        }
        let answer: ProjectTypes = self
            .read_json(self.get(&format!("/rest/api/3/project/{project}")))
            .await?;
        let mut out: Vec<JiraIssueType> = Vec::new();
        for t in answer.issue_types.into_iter().filter(|t| !t.subtask) {
            if !out.iter().any(|o| o.name.eq_ignore_ascii_case(&t.name)) {
                out.push(JiraIssueType {
                    id: t.id,
                    name: t.name,
                });
            }
        }
        Ok(out)
    }

    /// Creates a ticket in `project` and returns what Cockpit books: the key Jira gave it, the
    /// entry ID by the rule of the sync and the page of the ticket. A field Jira requires beyond
    /// these is Jira's to name in its refusal.
    pub async fn create_ticket(
        &self,
        project: &str,
        issue_type: &str,
        summary: &str,
        description: &str,
    ) -> Result<CreatedJiraTicket, Error> {
        if !cockpit_core::is_project_key(project) {
            return Err(bad_key(project));
        }
        let body = create_ticket_body(project, issue_type.trim(), summary.trim(), description);
        let answer: Created = self
            .read_json(
                self.request(reqwest::Method::POST, "/rest/api/3/issue")
                    .json(&body),
            )
            .await?;
        Ok(CreatedJiraTicket {
            id: text::id_from(&[&answer.key]),
            url: self.browse_url(&answer.key).unwrap_or_default(),
            key: answer.key,
        })
    }
}

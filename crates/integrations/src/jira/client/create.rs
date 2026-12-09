//! A new Jira ticket: the issue types a project offers (read only) and the call that creates the
//! ticket (`POST /rest/api/3/issue`, scope `write:jira-work`).

use cockpit_core::api::IssueType;
use cockpit_core::{CreatedJiraTicket, RequiredFieldInput, RequiredFieldValue};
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

pub(super) fn bad_key(project: &str) -> Error {
    Error::Coded(msg!(IntegrationsJiraBadProjectKey, project = project))
}

/// A field value in the shape Jira takes it. A number that does not parse becomes `null`.
fn field_json(value: &RequiredFieldInput) -> Value {
    match value {
        RequiredFieldInput::Text(t) => json!(t.trim()),
        RequiredFieldInput::Paragraph(t) => text_to_adf(t.trim()),
        RequiredFieldInput::Number(n) => {
            let n = n.trim();
            n.parse::<i64>()
                .map(Value::from)
                .unwrap_or_else(|_| json!(n.parse::<f64>().ok()))
        }
        RequiredFieldInput::Option(id) => json!({ "id": id.trim() }),
    }
}

/// The body that creates a ticket: project by key, issue type by name, the summary, if not
/// empty the description as ADF, and the further fields under their IDs.
pub fn create_ticket_body(
    project: &str,
    issue_type: &str,
    summary: &str,
    description: &str,
    extra: &[RequiredFieldValue],
) -> Value {
    let mut fields = json!({
        "project": { "key": project },
        "issuetype": { "name": issue_type },
        "summary": summary,
    });
    if !description.trim().is_empty() {
        fields["description"] = text_to_adf(description.trim());
    }
    for field in extra {
        fields[field.id.as_str()] = field_json(&field.value);
    }
    json!({ "fields": fields })
}

impl JiraClient {
    /// The issue types a new ticket of `project` can have, in Jira's order. Sub-tasks are left
    /// out (they need a parent), and every name appears once. Read only.
    pub async fn issue_types(&self, project: &str) -> Result<Vec<IssueType>, Error> {
        if !cockpit_core::is_project_key(project) {
            return Err(bad_key(project));
        }
        let answer: ProjectTypes = self
            .read_json(self.get(&format!("/rest/api/3/project/{project}")))
            .await?;
        let mut out: Vec<IssueType> = Vec::new();
        for t in answer.issue_types.into_iter().filter(|t| !t.subtask) {
            if !out.iter().any(|o| o.name.eq_ignore_ascii_case(&t.name)) {
                out.push(IssueType {
                    id: t.id,
                    name: t.name,
                });
            }
        }
        Ok(out)
    }

    /// Creates a ticket in `project` and returns what Cockpit books: the key Jira gave it, the
    /// entry ID by the rule of the sync and the page of the ticket. `extra` holds the further
    /// fields the project requires ([`JiraClient::create_fields`]); one that is still missing
    /// is Jira's to name in its refusal.
    pub async fn create_ticket(
        &self,
        project: &str,
        issue_type: &str,
        summary: &str,
        description: &str,
        extra: &[RequiredFieldValue],
    ) -> Result<CreatedJiraTicket, Error> {
        if !cockpit_core::is_project_key(project) {
            return Err(bad_key(project));
        }
        if !cockpit_core::new_ticket::fields_valid(extra) {
            return Err(Error::Coded(msg!(IntegrationsJiraCreateBadFields)));
        }
        let body = create_ticket_body(
            project,
            issue_type.trim(),
            summary.trim(),
            description,
            extra,
        );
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

//! Edits of a ticket in Jira: assignee, priority, title and description. Each needs only the
//! classic scope `write:jira-work` (plus the reads before it).

use cockpit_core::Priority;
use cockpit_i18n::msg;

use super::super::dto::EditMeta;
use super::JiraClient;
use crate::Error;
use crate::outbound::{
    JiraAssignee, JiraEdit, NoAccount, choose_account, choose_priority, jira_assignee_request,
    jira_fields_request, jira_priority_request,
};

impl JiraClient {
    /// Sends one edit of the ticket `key`.
    pub async fn edit(&self, key: &str, edit: &JiraEdit) -> Result<(), Error> {
        match edit {
            JiraEdit::Assign(who) => self.assign(key, who).await,
            JiraEdit::Priority(p) => self.priority_set(key, *p).await,
            JiraEdit::Fields {
                summary,
                description,
            } => self
                .send(&jira_fields_request(
                    key,
                    summary.as_deref(),
                    description.as_deref(),
                ))
                .await
                .map(|_| ()),
        }
    }

    /// Sets the assignee. A named person is looked up among the people Jira lets tickets of
    /// the project be assigned to (`GET /rest/api/3/user/assignable/search`); exactly one
    /// account must carry the name, otherwise nothing is sent.
    pub async fn assign(&self, key: &str, who: &JiraAssignee) -> Result<(), Error> {
        let account = match who {
            JiraAssignee::Me => Some(self.me().await?),
            JiraAssignee::Nobody => None,
            JiraAssignee::Named { name, project } => {
                let users = self.assignable_users(project, name).await?;
                match choose_account(&users, name) {
                    Ok(id) => Some(id.to_string()),
                    Err(NoAccount::None) => {
                        return Err(Error::Coded(msg!(
                            IntegrationsJiraEditNoAccount,
                            name = name,
                            key = key
                        )));
                    }
                    Err(NoAccount::Several) => {
                        return Err(Error::Coded(msg!(
                            IntegrationsJiraEditSeveralAccounts,
                            name = name,
                            key = key
                        )));
                    }
                }
            }
        };
        self.send(&jira_assignee_request(key, account.as_deref()))
            .await
            .map(|_| ())
    }

    /// Sets the priority: the priorities Jira allows for this ticket (`GET …/editmeta`), the
    /// first that means `target`, then `PUT` with its ID.
    pub async fn priority_set(&self, key: &str, target: Priority) -> Result<(), Error> {
        let meta: EditMeta = self
            .read_json(self.get(&format!("/rest/api/3/issue/{key}/editmeta")))
            .await?;
        let Some(field) = meta.fields.priority else {
            return Err(Error::Coded(msg!(
                IntegrationsJiraEditPriorityLocked,
                key = key
            )));
        };
        let value = choose_priority(&field.allowed_values, target).ok_or_else(|| {
            Error::Coded(msg!(
                IntegrationsJiraEditNoPriority,
                name = target.name_msg(),
                key = key
            ))
        })?;
        self.send(&jira_priority_request(key, &value.id))
            .await
            .map(|_| ())
    }
}

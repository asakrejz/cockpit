//! Handler of the sprint action: a Jira ticket moves into an open sprint of its board or back
//! to the backlog.

use cockpit_i18n::msg;

use super::*;
use crate::model::Source;

impl Workspace {
    pub(super) fn perform_move_to_sprint(
        &mut self,
        item: String,
        sprint: Option<Sprint>,
    ) -> Result<Vec<Note>, ActionError> {
        let key = self.key_of(&item)?;
        let current = self.item(&item).expect("key_of knows the entry");
        if !current.is_ticket() {
            return Err(ActionError::NotATicket);
        }
        if current.source != Source::Jira {
            return Err(ActionError::NotAJiraTicket);
        }
        let target = match sprint {
            Some(mut s) => {
                s.id = s.id.trim().to_string();
                s.name = s.name.trim().to_string();
                if s.jira_id().is_none() || !s.is_open() || s.name.is_empty() {
                    return Err(ActionError::InvalidInput);
                }
                Some(s)
            }
            None => None,
        };
        let unchanged = match (current.open_sprint(), &target) {
            (None, None) => true,
            (Some(now), Some(to)) => now.jira_id() == to.jira_id(),
            _ => false,
        };
        if unchanged {
            return Err(ActionError::Unchanged);
        }
        let text = match &target {
            Some(s) => msg!(CoreActionLogSprintMoved, key = key, sprint = &s.name),
            None => msg!(CoreActionLogSprintBacklog, key = key),
        };
        if let Some(i) = self.item_mut(&item) {
            i.sprint = target;
        }
        Ok(vec![Note::coded(Target::Item(item), text)])
    }
}

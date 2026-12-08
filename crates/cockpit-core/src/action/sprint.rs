//! Handler of the sprint action: a Jira ticket moves into an open sprint of its board or back
//! to the backlog.

use cockpit_i18n::msg;

use super::*;
use crate::model::Source;

/// The sprint a ticket can move into, with ID and name trimmed: it needs Jira's ID and a name and
/// must not be closed.
pub(super) fn sprint_target(mut sprint: Sprint) -> Result<Sprint, ActionError> {
    sprint.id = sprint.id.trim().to_string();
    sprint.name = sprint.name.trim().to_string();
    if sprint.jira_id().is_none() || !sprint.is_open() || sprint.name.is_empty() {
        return Err(ActionError::InvalidInput);
    }
    Ok(sprint)
}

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
        let target = sprint.map(sprint_target).transpose()?;
        if crate::sprints::same_place(current.open_sprint(), target.as_ref()) {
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

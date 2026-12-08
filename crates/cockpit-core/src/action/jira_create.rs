//! Handler of a new Jira ticket: the local entry once Jira has created the ticket, and the rules
//! that apply before Jira is asked at all, those of the optional choices included.

use cockpit_i18n::msg;

use super::inbox::check_assignee;
use super::sprint::sprint_target;
use super::*;
use crate::jira_ticket::key_in_project;
use crate::model::{Item, Kind, ME_MARK, Person, Priority, ReasonKind, Scope, Source};

impl Workspace {
    // One parameter per field of `Action::CreateJiraTicket` that has a rule or is booked, plus the
    // time.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn perform_create_jira_ticket(
        &mut self,
        project: String,
        issue_type: String,
        summary: String,
        description: String,
        created: Option<crate::CreatedJiraTicket>,
        sprint: Option<Sprint>,
        assignee: Option<Person>,
        fields: Vec<crate::JiraFieldValue>,
        at_ms: u64,
    ) -> Result<Vec<Note>, ActionError> {
        let (project, issue_type, summary) = (project.trim(), issue_type.trim(), summary.trim());
        if !crate::is_project_key(project) || issue_type.is_empty() || summary.is_empty() {
            return Err(ActionError::InvalidInput);
        }
        // A choice that would be refused on the new ticket stops the creation as a whole.
        if let Some(sprint) = sprint {
            sprint_target(sprint)?;
        }
        if let Some(person) = &assignee {
            check_assignee(person)?;
        }
        if !crate::jira_ticket::fields_valid(&fields) {
            return Err(ActionError::InvalidInput);
        }
        // Jira has to say yes first: without its answer there is nothing to show.
        let created = created.ok_or(ActionError::NeedsBackend)?;
        if created.id.trim().is_empty() || !key_in_project(&created.key, project) {
            return Err(ActionError::InvalidInput);
        }
        if self.item(&created.id).is_some() {
            return Err(ActionError::Unchanged);
        }
        let item = Item {
            id: created.id.clone(),
            kind: Kind::Ticket,
            source: Source::Jira,
            key: created.key.clone(),
            title: summary.to_string(),
            description: description.trim().to_string(),
            description_rich: None,
            reason: ReasonKind::Comment,
            reason_msg: Some(msg!(ReasonInProject)),
            reason_text: String::new(),
            time: String::new(),
            scope: Scope::Team,
            owner: Person::nobody(),
            status: TicketStatus::default(),
            priority: Priority::default(),
            branch: None,
            pr: None,
            agent_note: None,
            agent_note_msg: None,
            comments: Vec::new(),
            read: false,
            due: None,
            repo: None,
            labels: Vec::new(),
            sprint: None,
            issue_type: Some(issue_type.to_string()),
            reporter: Some(ME_MARK.to_string()),
            watching: false,
            team: None,
            updated_ms: Some(at_ms),
            url: Some(created.url.clone()).filter(|u| !u.is_empty()),
            details: None,
            project: None,
            co_assignees: Vec::new(),
            milestone: None,
        };
        self.items.insert(0, item);
        self.sync.items.push(created.id.clone());
        Ok(vec![Note::coded(
            Target::Item(created.id),
            msg!(
                CoreActionLogJiraTicketCreated,
                key = &created.key,
                project = project
            ),
        )])
    }
}

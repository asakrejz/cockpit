//! Handler of a new ticket: the rules that apply before the provider is asked at all (what the
//! provider takes, those of the optional choices included) and the local entry once it has
//! created the ticket.

use cockpit_i18n::msg;

use super::inbox::check_assignee;
use super::sprint::sprint_target;
use super::*;
use crate::capabilities::Capabilities;
use crate::model::{Item, Kind, ME_MARK, Person, Priority, ReasonKind, Scope, Source};
use crate::new_ticket::key_in_project;
use crate::project::{issue_id, issue_key};
use crate::{
    CreatedIssue, CreatedJiraTicket, CreatedOpenProjectTicket, CreatedTicket, NewTicket,
    TicketProvider,
};

impl Workspace {
    /// Checks a new ticket against what its provider takes ([`Capabilities::create`] and the
    /// features of the optional choices) and returns it with the texts trimmed.
    fn checked_new_ticket(
        &self,
        mut new: NewTicket,
        provider: TicketProvider,
    ) -> Result<NewTicket, ActionError> {
        let caps = Capabilities::of(provider.source());
        let creation = caps.create.ok_or(ActionError::NotOffered)?;
        new.project = new.project.trim().to_string();
        new.title = new.title.trim().to_string();
        new.description = new.description.trim().to_string();
        new.issue_type = new
            .issue_type
            .map(|t| t.trim().to_string())
            .filter(|t| !t.is_empty());
        if new.title.is_empty() || new.project.is_empty() {
            return Err(ActionError::InvalidInput);
        }
        match (creation.issue_types, &new.issue_type) {
            (true, None) => return Err(ActionError::InvalidInput),
            (false, Some(_)) => return Err(ActionError::NotOffered),
            _ => {}
        }
        match (creation.repository, &new.repo) {
            (true, Some(repo)) if crate::repo_name_valid(repo) => {}
            (true, _) => return Err(ActionError::InvalidInput),
            (false, Some(_)) => return Err(ActionError::NotOffered),
            (false, None) => {}
        }
        if new.status.is_some() && !creation.initial_status {
            return Err(ActionError::NotOffered);
        }
        if !new.fields.is_empty() {
            if !creation.required_fields {
                return Err(ActionError::NotOffered);
            }
            if !crate::new_ticket::fields_valid(&new.fields) {
                return Err(ActionError::InvalidInput);
            }
        }
        // A choice that would be refused on the new ticket stops the creation as a whole.
        if let Some(sprint) = new.iteration.take() {
            if !caps.moves_between_sprints() {
                return Err(ActionError::NotOffered);
            }
            new.iteration = Some(sprint_target(sprint)?);
        }
        if let Some(person) = &new.assignee {
            if caps.assign.is_none() {
                return Err(ActionError::NotOffered);
            }
            check_assignee(person)?;
        }
        if new.priority.is_some() && !caps.set_priority {
            return Err(ActionError::NotOffered);
        }
        if let Some(pr) = &new.from_pr {
            if pr.number == 0 || !crate::repo_name_valid(&pr.repo) {
                return Err(ActionError::InvalidInput);
            }
            let review = self
                .review(pr)
                .filter(|review| review.key() == *pr)
                .ok_or_else(|| ActionError::UnknownReview(pr.clone()))?;
            if !review.lacks_ticket()
                || self.items.iter().any(|item| {
                    item.is_ticket()
                        && (review.belongs_to(&item.key)
                            || item.pr.as_ref().is_some_and(|linked| linked.key() == *pr)
                            || item.project.as_ref().is_some_and(|project| {
                                project.linked_prs.iter().any(|linked| linked == pr)
                            }))
                })
            {
                return Err(ActionError::PullRequestHasTicket(pr.clone()));
            }
        }
        Ok(new)
    }

    pub(super) fn perform_create_ticket(
        &mut self,
        new: NewTicket,
        at_ms: u64,
    ) -> Result<Vec<Note>, ActionError> {
        // Without the backend nobody has said which provider the ticket goes to.
        let provider = new.provider.ok_or(ActionError::NeedsBackend)?;
        let new = self.checked_new_ticket(new, provider)?;
        // The provider has to say yes first: without its answer there is nothing to show.
        let created = new.created.clone().ok_or(ActionError::NeedsBackend)?;
        let (id, key) = created.item();
        let mut notes = match (provider, created) {
            (TicketProvider::Jira, CreatedTicket::Jira(created)) => {
                self.book_jira_ticket(&new, &created, at_ms)
            }
            (TicketProvider::GitHubProjects, CreatedTicket::GitHubIssue(created)) => {
                self.book_project_issue(&new, &created, at_ms)
            }
            (TicketProvider::OpenProject, CreatedTicket::OpenProject(created)) => {
                self.book_open_project_ticket(&new, &created, at_ms)
            }
            _ => Err(ActionError::InvalidInput),
        }?;
        if let Some(pr) = new.from_pr {
            // The review was checked before booking and the newly inserted ticket has no PR.
            // Neither can change between the checks and this link.
            self.link_pr(&id, &pr)
                .map_err(|_| ActionError::PullRequestHasTicket(pr.clone()))?;
            notes.push(Note::coded(
                Target::Item(id),
                msg!(
                    CoreActionLogTicketLinkedFromPr,
                    key = key,
                    pr = pr.to_string()
                ),
            ));
        }
        Ok(notes)
    }

    fn book_jira_ticket(
        &mut self,
        new: &NewTicket,
        created: &CreatedJiraTicket,
        at_ms: u64,
    ) -> Result<Vec<Note>, ActionError> {
        if !crate::is_project_key(&new.project)
            || created.id.trim().is_empty()
            || !key_in_project(&created.key, &new.project)
        {
            return Err(ActionError::InvalidInput);
        }
        if self.item(&created.id).is_some() {
            return Err(ActionError::Unchanged);
        }
        let item = Item {
            issue_type: new.issue_type.clone(),
            ..fresh_item(
                Source::Jira,
                &created.id,
                &created.key,
                new,
                &created.url,
                at_ms,
            )
        };
        self.items.insert(0, item);
        self.sync.items.push(created.id.clone());
        Ok(vec![Note::coded(
            Target::Item(created.id.clone()),
            msg!(
                CoreActionLogJiraTicketCreated,
                key = &created.key,
                project = &new.project
            ),
        )])
    }

    fn book_open_project_ticket(
        &mut self,
        new: &NewTicket,
        created: &CreatedOpenProjectTicket,
        at_ms: u64,
    ) -> Result<Vec<Note>, ActionError> {
        let number_ok = created
            .key
            .strip_prefix("OP-")
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if !crate::is_project_id(&new.project)
            || created.id.trim().is_empty()
            || !number_ok
            || created.project.id != new.project
        {
            return Err(ActionError::InvalidInput);
        }
        if self.item(&created.id).is_some() {
            return Err(ActionError::Unchanged);
        }
        let item = Item {
            issue_type: new.issue_type.clone(),
            open_project: Some(created.project.clone()),
            ..fresh_item(
                Source::OpenProject,
                &created.id,
                &created.key,
                new,
                &created.url,
                at_ms,
            )
        };
        self.items.insert(0, item);
        self.sync.items.push(created.id.clone());
        Ok(vec![Note::coded(
            Target::Item(created.id.clone()),
            msg!(
                CoreActionLogOpenprojectTicketCreated,
                key = &created.key,
                project = &created.project.id
            ),
        )])
    }

    fn book_project_issue(
        &mut self,
        new: &NewTicket,
        created: &CreatedIssue,
        at_ms: u64,
    ) -> Result<Vec<Note>, ActionError> {
        let meta = self
            .sync
            .project(&new.project)
            .ok_or_else(|| ActionError::UnknownField(new.project.clone()))?
            .clone();
        let id = issue_id(&created.repo, created.number);
        if self.item(&id).is_some() {
            return Err(ActionError::Unchanged);
        }
        let key = issue_key(&created.repo, created.number);
        let status_option = new.status.and_then(|s| {
            meta.status_def()
                .and_then(|d| crate::project::option_for(&d.options, s))
                .map(|o| o.id.clone())
        });
        let item = Item {
            status: new.status.unwrap_or_default(),
            repo: Some(created.repo.clone()),
            project: Some(crate::ProjectItem {
                project_id: meta.id.clone(),
                project: meta.reference().to_string(),
                project_title: meta.title.clone(),
                item_id: created.item_id.clone(),
                content_id: created.content_id.clone(),
                number: Some(created.number),
                status_option,
                ..Default::default()
            }),
            ..fresh_item(Source::GitHubProject, &id, &key, new, &created.url, at_ms)
        };
        self.items.insert(0, item);
        self.sync.items.push(id.clone());
        Ok(vec![Note::coded(
            Target::Item(id),
            msg!(CoreActionLogIssueCreated, key = key, project = meta.title),
        )])
    }
}

/// The entry of a ticket that has just been created: yours, unassigned, with the texts of the
/// request. The provider's own fields are set by the caller.
fn fresh_item(source: Source, id: &str, key: &str, new: &NewTicket, url: &str, at_ms: u64) -> Item {
    Item {
        id: id.to_string(),
        kind: Kind::Ticket,
        source,
        key: key.to_string(),
        title: new.title.clone(),
        description: new.description.clone(),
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
        issue_type: None,
        reporter: Some(ME_MARK.to_string()),
        watching: false,
        team: None,
        updated_ms: Some(at_ms),
        url: Some(url.to_string()).filter(|u| !u.is_empty()),
        details: None,
        project: None,
        co_assignees: Vec::new(),
        milestone: None,
        open_project: None,
    }
}

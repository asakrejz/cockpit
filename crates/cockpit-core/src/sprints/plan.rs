//! The planning view: the open Jira tickets of one project grouped like Jira's backlog, and the
//! moves that put several of them into one sprint at once.

use super::{same_place, sprint_choices};
use crate::TicketProvider;
use crate::action::Action;
use crate::model::{Item, Sprint, is_project_key};
use crate::workspace::Workspace;

/// One group of the planning view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlanSection {
    /// The sprint; `None` is the backlog.
    pub sprint: Option<Sprint>,
    /// The IDs of the tickets, in the order they came in.
    pub items: Vec<String>,
}

/// Groups the Jira tickets of `project` among `items` like Jira's backlog: one section per open
/// sprint in the order of [`sprint_choices`] (the sprints Jira `listed`, then those the tickets
/// stand in), empty sprints included, and the backlog last. A ticket whose sprint has no usable
/// ID gets a section of its own after the others; such a sprint is no target for a move.
pub fn plan_sections(items: &[&Item], project: &str, listed: &[Sprint]) -> Vec<PlanSection> {
    let tickets: Vec<&Item> = items
        .iter()
        .copied()
        .filter(|i| in_project(i, project))
        .collect();
    let known: Vec<Sprint> = tickets
        .iter()
        .filter_map(|i| i.open_sprint().cloned())
        .collect();
    let mut sections: Vec<PlanSection> = sprint_choices(listed, &known)
        .into_iter()
        .map(|s| PlanSection {
            sprint: Some(s),
            items: Vec::new(),
        })
        .collect();
    let mut backlog = Vec::new();
    for item in tickets {
        let Some(sprint) = item.open_sprint() else {
            backlog.push(item.id.clone());
            continue;
        };
        let at = sections.iter().position(|sec| {
            sec.sprint
                .as_ref()
                .is_some_and(|own| same_sprint(own, sprint))
        });
        match at {
            Some(at) => sections[at].items.push(item.id.clone()),
            None => sections.push(PlanSection {
                sprint: Some(sprint.clone()),
                items: vec![item.id.clone()],
            }),
        }
    }
    sections.push(PlanSection {
        sprint: None,
        items: backlog,
    });
    sections
}

/// The sprints of the sections that a ticket can move to: those with Jira's ID.
pub fn plan_targets(sections: &[PlanSection]) -> Vec<Sprint> {
    sections
        .iter()
        .filter_map(|s| s.sprint.clone())
        .filter(|s| s.jira_id().is_some())
        .collect()
}

/// Is the entry a Jira ticket of `project` (without regard to case)?
fn in_project(item: &Item, project: &str) -> bool {
    item.is_ticket()
        && item.capabilities().moves_between_sprints()
        && item
            .project()
            .is_some_and(|p| p.eq_ignore_ascii_case(project))
}

/// The same sprint: by Jira's ID when both have one, otherwise by name.
fn same_sprint(a: &Sprint, b: &Sprint) -> bool {
    match (a.jira_id(), b.jira_id()) {
        (Some(x), Some(y)) => x == y,
        _ => a.name.trim() == b.name.trim(),
    }
}

impl Workspace {
    /// The chosen project of the active ticket provider, or its only known project.
    pub fn plan_project(&self, provider: TicketProvider) -> Option<String> {
        if !provider.capabilities().moves_between_sprints() {
            return None;
        }
        let source = provider.source();
        if let Some(project) = self.saved_project_for(source) {
            return Some(project.to_string());
        }
        if let Some(project) = self.inbox_filter.project.as_deref()
            && match provider {
                TicketProvider::Jira => is_project_key(project),
                TicketProvider::OpenProject => self
                    .items
                    .iter()
                    .any(|i| i.source == source && i.project() == Some(project)),
                TicketProvider::GitHubProjects => false,
            }
        {
            return Some(project.to_string());
        }
        let mut projects = self
            .items
            .iter()
            .filter(|i| i.is_ticket() && i.source == source)
            .filter_map(Item::project);
        let first = projects.next()?;
        projects
            .all(|p| p.eq_ignore_ascii_case(first))
            .then(|| first.to_string())
    }

    /// The actions that move the chosen tickets into `target` (`None` = backlog): one
    /// [`Action::MoveToSprint`] per ticket with sprints that is not there yet, in the given order.
    /// Unknown entries, pull requests and tickets without sprints are left out.
    pub fn sprint_moves(&self, ids: &[String], target: Option<&Sprint>) -> Vec<Action> {
        ids.iter()
            .filter_map(|id| self.item(id))
            .filter(|i| i.is_ticket() && i.capabilities().moves_between_sprints())
            .filter(|i| !same_place(i.open_sprint(), target))
            .map(|i| Action::MoveToSprint {
                item: i.id.clone(),
                sprint: target.cloned(),
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;

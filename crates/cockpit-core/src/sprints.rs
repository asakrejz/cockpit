//! The sprints a Jira ticket can move to: the open sprints of the project's boards as Jira lists
//! them, plus the open sprints the synced tickets of the project already stand in. Names and
//! order come from Jira; nothing here knows a sprint by its name.

use crate::model::{Item, Sprint, SprintState};
use crate::workspace::Workspace;

mod plan;

pub use plan::{PlanSection, plan_sections, plan_targets};

/// Does a ticket in the open sprint `now` (`None` = backlog) already stand where `to` points? Two
/// sprints are the same by Jira's ID.
pub(crate) fn same_place(now: Option<&Sprint>, to: Option<&Sprint>) -> bool {
    match (now, to) {
        (None, None) => true,
        (Some(now), Some(to)) => now.jira_id() == to.jira_id(),
        _ => false,
    }
}

/// The targets in the order of Jira's backlog: the active sprints first, then the planned ones,
/// each in the order they come in (`listed` before `known`). Every sprint appears once (by
/// Jira's ID); closed sprints and sprints without a usable ID are left out.
pub fn sprint_choices(listed: &[Sprint], known: &[Sprint]) -> Vec<Sprint> {
    let mut out: Vec<Sprint> = Vec::new();
    for state in [SprintState::Active, SprintState::Future] {
        for s in listed.iter().chain(known).filter(|s| s.state == state) {
            let Some(id) = s.jira_id() else { continue };
            if out.iter().any(|o| o.jira_id() == Some(id)) {
                continue;
            }
            out.push(Sprint {
                id: id.to_string(),
                ..s.clone()
            });
        }
    }
    out
}

impl Workspace {
    /// The open sprints the synced Jira tickets of `project` stand in, in the order of the
    /// inbox. They stand in for Jira's list when the boards cannot be read. Sample data never
    /// counts: its sprints do not exist in Jira.
    pub fn known_sprints(&self, project: &str) -> Vec<Sprint> {
        let mut out: Vec<Sprint> = Vec::new();
        let in_project = |i: &&Item| {
            i.capabilities().moves_between_sprints()
                && self.sync.is_synced(&i.id)
                && i.project().is_some_and(|p| p.eq_ignore_ascii_case(project))
        };
        for s in self
            .items
            .iter()
            .filter(in_project)
            .filter_map(Item::open_sprint)
        {
            if s.jira_id().is_some() && !out.iter().any(|o| o.jira_id() == s.jira_id()) {
                out.push(s.clone());
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    fn sprint(id: &str, name: &str, state: SprintState) -> Sprint {
        Sprint {
            id: id.into(),
            name: name.into(),
            state,
            start: String::new(),
            end: String::new(),
        }
    }

    fn names(list: &[Sprint]) -> Vec<&str> {
        list.iter().map(|s| s.name.as_str()).collect()
    }

    #[test]
    fn active_sprints_come_first_then_the_planned_ones_in_jiras_order() {
        let listed = [
            sprint("29", "Next but one", SprintState::Future),
            sprint("27", "Now", SprintState::Active),
            sprint("31", "Refinement", SprintState::Future),
            sprint("28", "Next", SprintState::Future),
        ];
        assert_eq!(
            names(&sprint_choices(&listed, &[])),
            ["Now", "Next but one", "Refinement", "Next"]
        );
    }

    #[test]
    fn known_sprints_fill_in_without_doubles_and_closed_or_unusable_ones_drop_out() {
        let listed = [sprint("27", "Now", SprintState::Active)];
        let known = [
            sprint("27", "Now (old name)", SprintState::Active),
            sprint("40", "Ideas", SprintState::Future),
            sprint("26", "Last", SprintState::Closed),
            sprint("", "No ID", SprintState::Future),
            sprint("x1", "Odd ID", SprintState::Future),
        ];
        let out = sprint_choices(&listed, &known);
        assert_eq!(names(&out), ["Now", "Ideas"]);
    }

    #[test]
    fn the_known_sprints_are_the_open_ones_of_the_project_from_synced_tickets() {
        let mut w = demo::workspace();
        w.item_mut("bau142").unwrap().sprint = Some(sprint("12", "Sprint 12", SprintState::Active));
        assert!(
            w.known_sprints("BAU").is_empty(),
            "sample data is not in Jira"
        );
        w.sync.items = ["bau150", "bau142", "bau138", "doc7"]
            .map(String::from)
            .to_vec();
        w.item_mut("bau150").unwrap().sprint = Some(sprint("12", "Sprint 12", SprintState::Active));
        w.item_mut("bau142").unwrap().sprint = Some(sprint("12", "Sprint 12", SprintState::Active));
        w.item_mut("bau138").unwrap().sprint = Some(sprint("11", "Sprint 11", SprintState::Closed));
        w.item_mut("doc7").unwrap().sprint = Some(sprint("5", "Docs", SprintState::Future));
        assert_eq!(names(&w.known_sprints("bau")), ["Sprint 12"]);
        assert_eq!(names(&w.known_sprints("DOC")), ["Docs"]);
        assert!(w.known_sprints("WEB").is_empty());
    }
}

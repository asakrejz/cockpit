//! The ticket modules agree with the capabilities of their provider: a module plans only calls for
//! features its source has ([`Capabilities::of`]).

use super::actor_rule::{KINDS, every_action, kind, with_each_provider, ws_with_project};
use super::*;
use crate::github::projects::IssueWrite;
use cockpit_core::{AssigneesOf, Capabilities};

/// Whether the capabilities allow this ticket call. No wildcard arm, so a new call has to name the
/// capability it needs.
fn allowed(call: &TicketCall, can: &Capabilities) -> bool {
    match call {
        TicketCall::Jira(call) => match call {
            JiraCall::Comment { .. } => can.comment,
            JiraCall::Status { .. } => can.change_status,
            JiraCall::Sprint { .. } => can.moves_between_sprints(),
            JiraCall::Edit { edit, .. } => match edit {
                JiraEdit::Assign(_) => can.assign == Some(AssigneesOf::Project),
                JiraEdit::Priority(_) => can.set_priority,
                JiraEdit::Fields { .. } => can.edit_text,
            },
        },
        TicketCall::GitHubProjects(call) => match call {
            // Status and priority are fields of the project too.
            ProjectsCall::Field { .. } => can.project_fields,
            ProjectsCall::DraftEdit { .. } => can.draft_items && can.edit_text,
            ProjectsCall::Issue { write, .. } => match write {
                IssueWrite::Comment(_) => can.comment,
                IssueWrite::State { .. } => can.close_reopen,
                IssueWrite::Edit { .. } => can.edit_text,
                IssueWrite::Assign(_) => can.assign == Some(AssigneesOf::Repository),
                IssueWrite::Label { .. } => can.edit_labels,
            },
        },
        TicketCall::OpenProject(call) => match call {
            OpenProjectCall::Comment { .. } => can.comment,
            OpenProjectCall::Status { .. } => can.change_status,
            OpenProjectCall::Version { .. } => can.moves_between_sprints(),
            OpenProjectCall::Assign { .. } => can.assign == Some(AssigneesOf::Project),
            OpenProjectCall::Priority { .. } => can.set_priority,
            OpenProjectCall::Fields { .. } => can.edit_text,
        },
    }
}

/// Every action, aimed at `item` where it names one.
fn on_every_ticket(action: &Action, w: &Workspace) -> Vec<Action> {
    let json = serde_json::to_value(action).expect("an action serializes");
    let Some(fields) = json.as_object().and_then(|o| o.values().next()) else {
        return vec![action.clone()];
    };
    if fields.get("item").is_none() {
        return vec![action.clone()];
    }
    w.items
        .iter()
        .map(|i| {
            let mut json = json.clone();
            let fields = json.as_object_mut().and_then(|o| o.values_mut().next());
            fields.expect("checked above")["item"] = json!(i.id);
            serde_json::from_value(json).expect("the same action with another item")
        })
        .collect()
}

#[test]
fn a_module_plans_only_what_its_capabilities_allow() {
    let w = ws_with_project();
    let mut reached: Vec<&str> = Vec::new();
    for targets in with_each_provider() {
        for action in every_action() {
            // Also on the tickets of providers that lack the feature.
            for action in on_every_ticket(&action, &w) {
                let Ok(Some(planned)) = plan(&w, action.clone(), &targets) else {
                    continue;
                };
                reached.push(kind(&planned));
                let Outbound::Ticket(call) = &planned else {
                    continue;
                };
                assert_eq!(targets.tickets, Some(call.provider()), "{action:?}");
                let can = Capabilities::of(call.provider().source());
                assert!(allowed(call, &can), "{action:?} became {call:?}");
            }
        }
    }
    for k in KINDS {
        assert!(reached.contains(&k), "no action in the list became a {k}");
    }
}

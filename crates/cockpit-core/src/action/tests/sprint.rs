use super::*;
use crate::model::{Sprint, SprintState};

fn sprint(id: &str, name: &str, state: SprintState) -> Sprint {
    Sprint {
        id: id.into(),
        name: name.into(),
        state,
        start: String::new(),
        end: String::new(),
    }
}

/// The sample workspace with BAU-150 in the active sprint 12 and DOC-7 in none.
fn planned() -> Workspace {
    let mut w = ws();
    w.item_mut("bau150").unwrap().sprint = Some(sprint("12", "Sprint 12", SprintState::Active));
    w.item_mut("doc7").unwrap().sprint = None;
    w
}

fn move_to(item: &str, to: Option<Sprint>) -> Action {
    Action::MoveToSprint {
        item: item.into(),
        sprint: to,
    }
}

#[test]
fn a_ticket_moves_into_a_planned_sprint_and_back_to_the_backlog() {
    let mut w = planned();
    assert_eq!(w.item("bau150").unwrap().open_sprint().unwrap().id, "12");

    let applied = ok(
        &mut w,
        move_to(
            "bau150",
            Some(sprint(" 31 ", " Refinement ", SprintState::Future)),
        ),
        1,
    );
    assert_eq!(
        first_text(&w, &applied),
        "BAU-150 in „Refinement“ verschoben"
    );
    let now = w.item("bau150").unwrap().open_sprint().unwrap();
    assert_eq!(
        (now.id.as_str(), now.name.as_str()),
        ("31", "Refinement"),
        "ID and name without whitespace at the edges"
    );

    let applied = ok(&mut w, move_to("bau150", None), 1);
    assert_eq!(first_text(&w, &applied), "BAU-150 ins Backlog verschoben");
    assert!(w.item("bau150").unwrap().sprint.is_none());
}

#[test]
fn the_same_place_is_no_change() {
    let mut w = planned();
    let same = move_to(
        "bau150",
        Some(sprint("12", "Sprint 12", SprintState::Active)),
    );
    fails(&mut w, same, ActionError::Unchanged);
    // DOC-7 has no sprint: it already stands in the backlog.
    fails(&mut w, move_to("doc7", None), ActionError::Unchanged);
}

#[test]
fn a_ticket_whose_only_sprint_is_closed_stands_in_the_backlog() {
    let mut w = planned();
    w.item_mut("bau150").unwrap().sprint = Some(sprint("11", "Sprint 11", SprintState::Closed));
    fails(&mut w, move_to("bau150", None), ActionError::Unchanged);
    ok(
        &mut w,
        move_to(
            "bau150",
            Some(sprint("12", "Sprint 12", SprintState::Active)),
        ),
        1,
    );
}

#[test]
fn the_target_needs_a_jira_id_a_name_and_must_be_open() {
    let mut w = planned();
    for bad in [
        sprint("", "Sprint 13", SprintState::Future),
        sprint("abc", "Sprint 13", SprintState::Future),
        sprint("0", "Sprint 13", SprintState::Future),
        sprint("13", "  ", SprintState::Future),
        sprint("11", "Sprint 11", SprintState::Closed),
    ] {
        fails(
            &mut w,
            move_to("bau150", Some(bad)),
            ActionError::InvalidInput,
        );
    }
}

#[test]
fn only_jira_tickets_move_between_sprints() {
    let mut w = planned();
    fails(&mut w, move_to("pr87", None), ActionError::NotATicket);
    fails(
        &mut w,
        move_to("nope", None),
        ActionError::UnknownItem("nope".into()),
    );
    let mut issue = w.item("bau150").unwrap().clone();
    issue.id = "gh-acme-app-9".into();
    issue.key = "acme/app#9".into();
    issue.source = crate::model::Source::GitHubProject;
    w.items.push(issue);
    fails(
        &mut w,
        move_to("gh-acme-app-9", None),
        ActionError::NotAJiraTicket,
    );
}

#[test]
fn an_old_action_without_a_sprint_means_the_backlog() {
    let a: Action = serde_json::from_str(r#"{"MoveToSprint":{"item":"bau150"}}"#).unwrap();
    assert_eq!(a, move_to("bau150", None));
}

use super::*;
use crate::demo;
use crate::model::SprintState;

fn sprint(id: &str, name: &str, state: SprintState) -> Sprint {
    Sprint {
        id: id.into(),
        name: name.into(),
        state,
        start: String::new(),
        end: String::new(),
    }
}

/// BAU-150 and BAU-142 in the active sprint 12, BAU-138 in a closed one, DOC-7 planned.
fn ws() -> Workspace {
    let mut w = demo::workspace();
    w.item_mut("bau150").unwrap().sprint = Some(sprint("12", "Sprint 12", SprintState::Active));
    w.item_mut("bau142").unwrap().sprint = Some(sprint("12", "Sprint 12", SprintState::Active));
    w.item_mut("bau138").unwrap().sprint = Some(sprint("11", "Sprint 11", SprintState::Closed));
    w.item_mut("doc7").unwrap().sprint = Some(sprint("5", "Docs", SprintState::Future));
    w
}

fn shape(sections: &[PlanSection]) -> Vec<(String, Vec<String>)> {
    sections
        .iter()
        .map(|s| {
            let name = s
                .sprint
                .as_ref()
                .map_or("-".to_string(), |s| s.name.clone());
            (name, s.items.clone())
        })
        .collect()
}

#[test]
fn tickets_fall_into_jiras_sprints_in_order_and_the_rest_into_the_backlog() {
    let w = ws();
    let items: Vec<&Item> = w.items.iter().collect();
    let listed = [
        sprint("13", "Refinement", SprintState::Future),
        sprint("12", "Sprint 12", SprintState::Active),
    ];
    let sections = plan_sections(&items, "bau", &listed);
    let shape = shape(&sections);
    assert_eq!(shape[0].0, "Sprint 12");
    assert!(shape[0].1.contains(&"bau150".to_string()));
    assert!(shape[0].1.contains(&"bau142".to_string()));
    assert_eq!(
        shape[1],
        ("Refinement".to_string(), vec![]),
        "empty sprints stay"
    );
    let backlog = shape.last().unwrap();
    assert_eq!(backlog.0, "-");
    assert!(
        backlog.1.contains(&"bau138".to_string()),
        "a closed sprint counts as backlog"
    );
    assert!(
        !backlog.1.contains(&"doc7".to_string()),
        "other projects drop out"
    );
    assert!(
        sections
            .iter()
            .flat_map(|s| &s.items)
            .all(|id| w.item(id).unwrap().is_ticket()),
        "pull requests drop out"
    );
}

#[test]
fn sprints_jira_did_not_list_come_from_the_tickets() {
    let w = ws();
    let items: Vec<&Item> = w.items.iter().collect();
    let sections = plan_sections(&items, "BAU", &[]);
    assert_eq!(shape(&sections)[0].0, "Sprint 12");
    assert_eq!(sections.len(), 2, "Sprint 12 and the backlog");
}

#[test]
fn a_sprint_without_id_gets_its_own_section_but_is_no_target() {
    let mut w = ws();
    w.item_mut("bau142").unwrap().sprint = Some(sprint("", "Old", SprintState::Active));
    let items: Vec<&Item> = w.items.iter().collect();
    let sections = plan_sections(&items, "BAU", &[]);
    let names: Vec<String> = shape(&sections).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["Sprint 12", "Old", "-"]);
    let targets: Vec<String> = plan_targets(&sections)
        .into_iter()
        .map(|s| s.name)
        .collect();
    assert_eq!(targets, ["Sprint 12"]);
}

#[test]
fn moves_skip_tickets_already_there_and_anything_but_jira_tickets() {
    let w = ws();
    let pr = w
        .items
        .iter()
        .find(|i| !i.is_ticket())
        .expect("the sample data has a pull request")
        .id
        .clone();
    let ids = vec![
        "bau150".to_string(),
        "bau138".to_string(),
        "doc7".to_string(),
        pr,
        "nope".to_string(),
    ];
    let to = sprint("12", "Sprint 12", SprintState::Active);
    let moved: Vec<String> = w
        .sprint_moves(&ids, Some(&to))
        .into_iter()
        .map(|a| match a {
            Action::MoveToSprint { item, sprint } => {
                assert_eq!(sprint.as_ref(), Some(&to));
                item
            }
            other => panic!("unexpected action {other:?}"),
        })
        .collect();
    assert_eq!(moved, ["bau138", "doc7"]);
    assert_eq!(
        w.sprint_moves(&ids, None).len(),
        2,
        "bau150 and doc7; bau138 is in the backlog already"
    );
}

#[test]
fn the_plan_project_is_the_chosen_one_or_the_only_one() {
    let mut w = ws();
    w.jira_project = Some("BAU".into());
    assert_eq!(w.plan_project().as_deref(), Some("BAU"));
    w.jira_project = None;
    w.inbox_filter.project = Some("DOC".into());
    assert_eq!(w.plan_project().as_deref(), Some("DOC"));
    w.inbox_filter.project = Some(crate::filters::NO_TICKET.into());
    assert_eq!(w.plan_project(), None, "several projects, none chosen");
    w.items.retain(|i| i.project().is_none_or(|p| p == "BAU"));
    assert_eq!(w.plan_project().as_deref(), Some("BAU"));
}

use super::*;
use crate::demo;
use crate::model::{Source, SprintState};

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
    assert_eq!(w.plan_project(TicketProvider::Jira).as_deref(), Some("BAU"));
    w.jira_project = None;
    w.inbox_filter.project = Some("DOC".into());
    assert_eq!(w.plan_project(TicketProvider::Jira).as_deref(), Some("DOC"));
    w.inbox_filter.project = Some(crate::filters::NO_TICKET.into());
    assert_eq!(
        w.plan_project(TicketProvider::Jira),
        None,
        "several projects, none chosen"
    );
    w.items.retain(|i| i.project().is_none_or(|p| p == "BAU"));
    assert_eq!(w.plan_project(TicketProvider::Jira).as_deref(), Some("BAU"));
}

fn work_package(id: u32, project: &str, version: Option<Sprint>) -> Item {
    let mut item = ws().items[0].clone();
    item.id = format!("op{id}");
    item.key = format!("OP-{id}");
    item.source = Source::OpenProject;
    item.sprint = version;
    item.open_project = Some(crate::OpenProjectRef {
        id: project.into(),
        name: project.into(),
    });
    item
}

#[test]
fn open_project_versions_group_the_planning_view_and_work_packages_move_between_them() {
    let mut w = Workspace {
        items: vec![
            work_package(
                1,
                "demo-project",
                Some(sprint("7", "1.0", SprintState::Active)),
            ),
            work_package(2, "demo-project", None),
            work_package(3, "other", Some(sprint("8", "2.0", SprintState::Future))),
        ],
        ..Workspace::default()
    };
    let items: Vec<&Item> = w.items.iter().collect();
    // A project identifier with a hyphen is a project of the planning view.
    assert_eq!(
        shape(&plan_sections(&items, "demo-project", &[])),
        [
            ("1.0".to_string(), vec!["op1".to_string()]),
            ("-".to_string(), vec!["op2".to_string()]),
        ]
    );
    // With the project chosen in the filter the view has its project.
    w.inbox_filter.project = Some("demo-project".into());
    assert_eq!(
        w.plan_project(TicketProvider::OpenProject).as_deref(),
        Some("demo-project")
    );
    // Work packages move between versions, and out of them, like tickets between sprints.
    let ids = ["op1".to_string(), "op2".to_string()];
    let target = sprint("9", "x", SprintState::Active);
    let moves = w.sprint_moves(&ids, Some(&target));
    let moved: Vec<&str> = moves
        .iter()
        .map(|a| match a {
            Action::MoveToSprint { item, .. } => item.as_str(),
            other => panic!("not a move: {other:?}"),
        })
        .collect();
    assert_eq!(moved, ["op1", "op2"]);
    let to_backlog = w.sprint_moves(&ids, None);
    assert_eq!(to_backlog.len(), 1, "op2 is in no version already");
}

#[test]
fn a_saved_jira_project_does_not_hide_other_providers_or_choose_their_plan() {
    let mut w = ws();
    w.jira_project = Some("BAU".into());
    let first = work_package(1, "demo-project", None);
    let second = work_package(2, "other", None);
    let seed = demo::seed();
    let issue = seed
        .items
        .iter()
        .find(|i| i.source == Source::GitHubProject)
        .unwrap();
    assert!(w.in_project(&first));
    assert!(w.in_project(issue));
    assert!(!w.in_project(w.item_by_key("DOC-7").unwrap()));
    w.items.extend([first, second]);

    // Old Jira choices are not candidates for the active OpenProject board.
    w.inbox_filter.project = Some("BAU".into());
    assert_eq!(w.plan_project(TicketProvider::OpenProject), None);
    w.inbox_filter.project = Some("other".into());
    assert_eq!(
        w.plan_project(TicketProvider::OpenProject).as_deref(),
        Some("other")
    );
    assert_eq!(w.plan_project(TicketProvider::Jira).as_deref(), Some("BAU"));

    // An older OpenProject selection is still honored when the project is known.
    w.jira_project = Some("demo-project".into());
    assert!(w.in_project(w.item("op1").unwrap()));
    assert!(!w.in_project(w.item("op2").unwrap()));
    assert!(w.in_project(w.item_by_key("DOC-7").unwrap()));
    assert_eq!(
        w.plan_project(TicketProvider::OpenProject).as_deref(),
        Some("demo-project")
    );
}

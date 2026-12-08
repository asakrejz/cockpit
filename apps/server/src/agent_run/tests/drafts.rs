use super::*;
use cockpit_core::{DraftCheckout, DraftKind, DraftTarget};

fn with_draft() -> (Workspace, String) {
    let mut ws = demo::workspace();
    ws.apply(
        Action::StartTicketDraft {
            target: DraftTarget::Jira {
                project: "BAU".into(),
                issue_types: vec!["Bug".into()],
            },
            text: "Saving fails.".into(),
            checkout: DraftCheckout {
                repo: "acme/app".into(),
                base_branch: "main".into(),
            },
        },
        Actor::User,
        T,
    )
    .unwrap();
    let key = ws.ticket_draft(DraftKind::Jira).unwrap().key.clone();
    (ws, key)
}

#[test]
fn the_watcher_starts_a_draft_and_ends_containers_that_are_no_longer_needed() {
    let (mut ws, key) = with_draft();
    assert_eq!(
        plan_instructions(&ws, &HashMap::new(), &[]),
        [Instruction::Start(key.clone(), Mode::Draft)]
    );
    assert!(plan_instructions(&ws, &HashMap::new(), std::slice::from_ref(&key)).is_empty());
    let running = HashMap::from([(key.clone(), info(Mode::Draft))]);
    assert!(plan_instructions(&ws, &running, &[]).is_empty());
    ws.apply(
        Action::ReportAgent {
            run: key.clone(),
            report: AgentReport::Failed {
                reason: cockpit_i18n::Msg::raw("no"),
            },
        },
        Actor::Agent,
        T,
    )
    .unwrap();
    assert_eq!(
        plan_instructions(&ws, &running, &[]),
        [Instruction::Stop(key.clone())]
    );
    ws.apply(
        Action::DiscardTicketDraft { draft: key.clone() },
        Actor::User,
        T,
    )
    .unwrap();
    assert_eq!(
        plan_instructions(&ws, &running, &[]),
        [Instruction::Stop(key)]
    );
}

#[test]
fn a_proposal_is_limited_and_only_counts_in_a_draft_run() {
    let long = "x".repeat(9_000);
    let line = format!(
        r#"{{"t":"draft","title":"{long}","description":"{long}","issue_type":"Bug","priority":"low"}}"#
    );
    let event = line_read(&line).unwrap();
    let Event::Draft {
        title, description, ..
    } = &event
    else {
        panic!("not a draft: {event:?}");
    };
    assert_eq!(
        (title.chars().count(), description.chars().count()),
        (255, 8_000)
    );
    assert!(matches!(
        as_message(&event, Mode::Draft),
        Some(AgentReport::TicketDraft { .. })
    ));
    for mode in [Mode::Plan, Mode::Implement, Mode::Review] {
        assert!(as_message(&event, mode).is_none(), "{mode:?}");
    }
    // A draft run takes steps and the proposal, nothing else.
    let other = line_read(r#"{"t":"files","files":["a"]}"#).unwrap();
    assert!(as_message(&other, Mode::Draft).is_none());
}

#[test]
fn the_job_of_an_issue_draft_names_the_project_by_its_title() {
    let (ws, _) = with_draft();
    let mut draft = ws.ticket_draft(DraftKind::Jira).unwrap().clone();
    draft.target = DraftTarget::Project {
        project: "PVT_unknown".into(),
        repo: "acme/app".into(),
    };
    let job = draft_job(&ws, &draft);
    assert_eq!(job["mode"], "draft");
    assert_eq!(job["draft"]["kind"], "project");
    assert_eq!(job["draft"]["project"], "");
    assert_eq!(job["draft"]["issue_types"], serde_json::json!([]));
    assert_eq!(job["draft"]["problem"], "Saving fails.");
}

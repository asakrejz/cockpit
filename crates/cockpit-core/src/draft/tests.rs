use cockpit_i18n::{Lang, Msg};

use super::*;
use crate::{Action, ActionError, Actor, AgentError, AgentOptions, Workspace, demo, persist};

const NOW: u64 = 1_800_000_000_000;

fn jira() -> DraftTarget {
    DraftTarget::Jira {
        project: " BAU ".into(),
        issue_types: vec!["Task".into(), "Bug".into(), " Bug ".into(), " ".into()],
    }
}

fn project() -> DraftTarget {
    DraftTarget::Project {
        project: "PVT_1".into(),
        repo: "acme/app".into(),
    }
}

fn start(target: DraftTarget) -> Action {
    Action::StartTicketDraft {
        target,
        text: "  Saving fails.  ".into(),
        checkout: DraftCheckout {
            repo: "acme/app".into(),
            base_branch: "main".into(),
        },
    }
}

fn report(w: &mut Workspace, key: &str, r: AgentReport) -> Result<(), ActionError> {
    w.apply(
        Action::ReportAgent {
            run: key.into(),
            report: r,
        },
        Actor::Agent,
        NOW,
    )
    .map(|_| ())
}

fn step(input_tokens: u64) -> AgentReport {
    AgentReport::Step {
        title: "Read file".into(),
        text: "a.rs".into(),
        input_tokens,
        output_tokens: 10,
        millis: 500,
    }
}

fn proposal() -> AgentReport {
    AgentReport::TicketDraft {
        title: "Saving fails".into(),
        description: "## Problem".into(),
        issue_type: "bug".into(),
        priority: "high".into(),
    }
}

fn done() -> AgentReport {
    AgentReport::Done {
        summary: Msg::raw("Draft written."),
    }
}

/// A workspace with a working Jira draft and its key.
fn started() -> (Workspace, String) {
    let mut w = demo::workspace();
    w.apply(start(jira()), Actor::User, NOW).unwrap();
    let key = w.ticket_draft(DraftKind::Jira).unwrap().key.clone();
    (w, key)
}

#[test]
fn a_start_stores_a_cleaned_draft_under_its_own_key() {
    let (w, key) = started();
    let d = w.draft_by_key(&key).unwrap();
    assert_eq!(key, format!("draft:jira:{NOW}"));
    assert_eq!(d.text, "Saving fails.");
    assert_eq!(
        d.target,
        DraftTarget::Jira {
            project: "BAU".into(),
            issue_types: vec!["Task".into(), "Bug".into()],
        }
    );
    assert!(d.is_running());
    // No run, no ticket and nothing new in the inbox.
    assert!(w.runs.iter().all(|r| r.key() != key));
    assert_eq!(w.items, demo::workspace().items);
    assert!(w.item_by_key(&key).is_none() && w.run(&key).is_none());
}

#[test]
fn only_the_user_starts_and_discards_and_only_the_agent_reports() {
    let mut w = demo::workspace();
    for actor in [Actor::Agent, Actor::System] {
        assert_eq!(
            w.apply(start(jira()), actor, NOW),
            Err(ActionError::UserOnly(actor))
        );
    }
    let (mut w, key) = started();
    assert_eq!(
        w.apply(
            Action::DiscardTicketDraft { draft: key.clone() },
            Actor::Agent,
            NOW
        ),
        Err(ActionError::UserOnly(Actor::Agent))
    );
    let from_user = Action::ReportAgent {
        run: key,
        report: proposal(),
    };
    assert_eq!(
        w.apply(from_user, Actor::User, NOW),
        Err(ActionError::AgentOnly)
    );
}

#[test]
fn unusable_input_is_refused() {
    let mut w = demo::workspace();
    let bad_targets = [
        DraftTarget::Jira {
            project: "not a key".into(),
            issue_types: vec!["Task".into()],
        },
        DraftTarget::Jira {
            project: "BAU".into(),
            issue_types: Vec::new(),
        },
        DraftTarget::Project {
            project: "PVT_1".into(),
            repo: "app".into(),
        },
        DraftTarget::Project {
            project: " ".into(),
            repo: "acme/app".into(),
        },
    ];
    for target in bad_targets {
        assert_eq!(
            w.apply(start(target), Actor::User, NOW),
            Err(ActionError::InvalidInput)
        );
    }
    for text in [" ".to_string(), "x".repeat(MAX_PROBLEM + 1)] {
        let action = Action::StartTicketDraft {
            target: jira(),
            text,
            checkout: DraftCheckout {
                repo: "acme/app".into(),
                base_branch: "main".into(),
            },
        };
        assert_eq!(
            w.apply(action, Actor::User, NOW),
            Err(ActionError::InvalidInput)
        );
    }
    // Without a checkout (the backend sets it) nothing starts.
    let action = Action::StartTicketDraft {
        target: jira(),
        text: "x".into(),
        checkout: DraftCheckout::default(),
    };
    assert_eq!(
        w.apply(action, Actor::User, NOW),
        Err(ActionError::InvalidInput)
    );
    assert!(w.drafts.is_empty());
}

#[test]
fn one_draft_per_kind_and_the_parallel_limit_applies() {
    let (mut w, _) = started();
    assert_eq!(
        w.apply(start(jira()), Actor::User, NOW + 1),
        Err(ActionError::Agent(AgentError::AlreadyRunning))
    );
    // The other kind has its own slot.
    w.apply(start(project()), Actor::User, NOW + 1).unwrap();
    assert_eq!(w.drafts.len(), 2);
    assert_eq!(w.consuming_agents(), 2);
    w.limits.max_parallel = 2;
    let ticket = Action::StartAgent {
        ticket: "BAU-142".into(),
        options: AgentOptions {
            plan_first: false,
            ..AgentOptions::default()
        },
    };
    assert_eq!(
        w.apply(ticket, Actor::User, NOW),
        Err(ActionError::ParallelLimit(2))
    );
}

#[test]
fn the_reports_lead_to_a_proposal_that_a_new_start_replaces() {
    let (mut w, key) = started();
    report(
        &mut w,
        &key,
        AgentReport::Started {
            detail: Msg::raw("up"),
        },
    )
    .unwrap();
    report(&mut w, &key, step(1_000)).unwrap();
    let d = w.draft_by_key(&key).unwrap();
    assert_eq!((d.steps, d.progress.as_str()), (1, "Read file: a.rs"));
    assert_eq!(w.spend.last().unwrap().ticket, key);
    report(&mut w, &key, proposal()).unwrap();
    // Not ready before the run says so.
    assert!(w.draft_by_key(&key).unwrap().proposal().is_none());
    report(&mut w, &key, done()).unwrap();
    let p = w.draft_by_key(&key).unwrap().proposal().unwrap();
    assert_eq!(
        (p.title.as_str(), p.issue_type.as_str(), p.priority),
        ("Saving fails", "Bug", Some(Priority::High))
    );
    // A finished draft takes nothing more.
    assert_eq!(
        report(&mut w, &key, proposal()),
        Err(ActionError::NothingToDo)
    );
    w.apply(start(jira()), Actor::User, NOW + 5).unwrap();
    assert!(w.draft_by_key(&key).is_none());
    assert_eq!(w.drafts.len(), 1);
}

#[test]
fn a_run_without_a_usable_proposal_fails() {
    let (mut w, key) = started();
    let blank = AgentReport::TicketDraft {
        title: "  ".into(),
        description: "x".into(),
        issue_type: String::new(),
        priority: String::new(),
    };
    assert_eq!(report(&mut w, &key, blank), Err(ActionError::NothingToDo));
    report(&mut w, &key, done()).unwrap();
    let d = w.draft_by_key(&key).unwrap();
    assert_eq!(d.state, DraftState::Failed);
    assert!(
        d.ended
            .as_ref()
            .unwrap()
            .render(Lang::En)
            .contains("no draft")
    );

    let (mut w, key) = started();
    report(&mut w, &key, proposal()).unwrap();
    report(
        &mut w,
        &key,
        AgentReport::Failed {
            reason: Msg::raw("endpoint down"),
        },
    )
    .unwrap();
    let d = w.draft_by_key(&key).unwrap();
    assert_eq!((d.state, &d.result), (DraftState::Failed, &None));
    assert!(
        w.log
            .last()
            .unwrap()
            .text_in(Lang::En)
            .contains("endpoint down")
    );
}

#[test]
fn reports_of_a_run_do_not_apply_to_a_draft() {
    let (mut w, key) = started();
    let others = [
        AgentReport::Files { files: Vec::new() },
        AgentReport::Question {
            text: "?".into(),
            suggestions: Vec::new(),
        },
        AgentReport::ReviewSummary { text: "x".into() },
    ];
    for r in others {
        assert_eq!(report(&mut w, &key, r), Err(ActionError::NothingToDo));
    }
    // And a draft proposal never lands on a run.
    w.apply(
        Action::StartAgent {
            ticket: "BAU-142".into(),
            options: AgentOptions {
                plan_first: false,
                ..AgentOptions::default()
            },
        },
        Actor::User,
        NOW,
    )
    .unwrap();
    assert_eq!(
        report(&mut w, "BAU-142", proposal()),
        Err(ActionError::NothingToDo)
    );
}

#[test]
fn a_limit_ends_the_draft() {
    let (mut w, key) = started();
    w.limits.run_budget_cents = Some(1);
    report(&mut w, &key, step(1_000_000)).unwrap();
    let d = w.draft_by_key(&key).unwrap();
    assert_eq!(d.state, DraftState::Failed);
    assert!(
        d.ended
            .as_ref()
            .unwrap()
            .render(Lang::De)
            .contains("Grenze")
    );
    assert_eq!(w.consuming_agents(), 0);
}

#[test]
fn discarding_removes_it_and_keeps_the_ledger() {
    let (mut w, key) = started();
    report(&mut w, &key, step(1_000)).unwrap();
    let charges = w.spend.len();
    w.apply(
        Action::DiscardTicketDraft { draft: key.clone() },
        Actor::User,
        NOW,
    )
    .unwrap();
    assert!(w.drafts.is_empty());
    assert_eq!(w.spend.len(), charges);
    assert_eq!(report(&mut w, &key, done()), Err(ActionError::NothingToDo));
    assert_eq!(
        w.apply(Action::DiscardTicketDraft { draft: key }, Actor::User, NOW),
        Err(ActionError::NothingToDo)
    );
}

#[test]
fn a_stored_state_keeps_the_draft_and_one_without_drafts_loads() {
    let (mut w, key) = started();
    report(&mut w, &key, proposal()).unwrap();
    report(&mut w, &key, done()).unwrap();
    let saved = persist::save_with_revision(&w, 1);
    assert_eq!(
        persist::load_with_revision(&saved).unwrap().0.drafts,
        w.drafts
    );
    // A state without drafts has no such field at all.
    assert!(!persist::save_with_revision(&demo::workspace(), 1).contains("\"drafts\""));
}

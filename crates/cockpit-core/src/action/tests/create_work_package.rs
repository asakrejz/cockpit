//! A new OpenProject work package: what the rules take before the provider is asked, and what is
//! booked once it has answered.

use super::*;
use crate::model::{Kind, Priority, Source, Sprint, SprintState};
use crate::{CreatedOpenProjectTicket, CreatedTicket, NewTicket, OpenProjectRef, TicketProvider};

fn answer(project: &str) -> CreatedTicket {
    CreatedTicket::OpenProject(CreatedOpenProjectTicket {
        id: "op-205".into(),
        key: "OP-205".into(),
        url: "https://openproject.example.com/work_packages/205".into(),
        project: OpenProjectRef {
            id: project.into(),
            name: "Demo project".into(),
        },
    })
}

fn work_package(created: Option<CreatedTicket>) -> NewTicket {
    NewTicket {
        provider: Some(TicketProvider::OpenProject),
        project: "demo-project".into(),
        issue_type: Some("Task".into()),
        title: "Add an export button".into(),
        description: "Users want a CSV export.".into(),
        created,
        ..NewTicket::default()
    }
}

fn create(new: NewTicket) -> Action {
    Action::CreateTicket(Box::new(new))
}

#[test]
fn a_created_work_package_is_booked_with_its_project_and_counts_as_synced() {
    let mut w = ws();
    w.apply(
        create(work_package(Some(answer("demo-project")))),
        Actor::User,
        42,
    )
    .unwrap();
    let item = &w.items[0];
    assert_eq!((item.id.as_str(), item.key.as_str()), ("op-205", "OP-205"));
    assert_eq!(
        (item.source, item.kind),
        (Source::OpenProject, Kind::Ticket)
    );
    assert_eq!(item.issue_type.as_deref(), Some("Task"));
    // The later steps (assignee, version) need the project of the work package.
    assert_eq!(item.project(), Some("demo-project"));
    assert!(w.sync.is_synced("op-205"));
    assert_eq!(
        w.open_projects(),
        [("demo-project".into(), "Demo project".into())]
    );
}

#[test]
fn the_rules_run_on_the_trial_answer_before_openproject_is_asked() {
    let new = work_package(None);
    let trial = new
        .with_trial_answer()
        .expect("OpenProject has a trial answer");
    let mut w = ws();
    w.apply(create(trial), Actor::User, 1).unwrap();
    // Without an answer there is nothing to book.
    assert_eq!(
        w.apply(create(new), Actor::User, 1),
        Err(ActionError::NeedsBackend)
    );
}

#[test]
fn what_openproject_does_not_take_is_refused() {
    let mut w = ws();
    let refused = |new: NewTicket| {
        let trial = new.with_trial_answer().unwrap();
        ws().apply(create(trial), Actor::User, 1)
    };
    // A type is required, a repository and a start status are not for OpenProject.
    let untyped = NewTicket {
        issue_type: None,
        ..work_package(None)
    };
    assert_eq!(refused(untyped), Err(ActionError::InvalidInput));
    let repo = NewTicket {
        repo: Some("acme/app".into()),
        ..work_package(None)
    };
    assert_eq!(refused(repo), Err(ActionError::NotOffered));
    let status = NewTicket {
        status: Some(crate::TicketStatus::Review),
        ..work_package(None)
    };
    assert_eq!(refused(status), Err(ActionError::NotOffered));
    // The answer must belong to the project it was asked for and carry a work package key.
    assert_eq!(
        w.apply(
            create(work_package(Some(answer("other-project")))),
            Actor::User,
            1
        ),
        Err(ActionError::InvalidInput)
    );
    let CreatedTicket::OpenProject(mut odd) = answer("demo-project") else {
        unreachable!()
    };
    odd.key = "BAU-205".into();
    assert_eq!(
        w.apply(
            create(work_package(Some(CreatedTicket::OpenProject(odd)))),
            Actor::User,
            1
        ),
        Err(ActionError::InvalidInput)
    );
}

#[test]
fn the_choices_that_follow_are_checked_like_for_any_provider() {
    let version = Sprint {
        id: "8".into(),
        name: "Release 2.0".into(),
        state: SprintState::Future,
        start: String::new(),
        end: String::new(),
    };
    let new = NewTicket {
        iteration: Some(version),
        priority: Some(Priority::High),
        assignee: Some(crate::Person::me()),
        ..work_package(None)
    };
    let trial = new.with_trial_answer().unwrap();
    ws().apply(create(trial), Actor::User, 1).unwrap();
    // A closed version cannot be a target.
    let closed = NewTicket {
        iteration: Some(Sprint {
            id: "9".into(),
            name: "Release 0.9".into(),
            state: SprintState::Closed,
            start: String::new(),
            end: String::new(),
        }),
        ..work_package(None)
    };
    let trial = closed.with_trial_answer().unwrap();
    assert_eq!(
        ws().apply(create(trial), Actor::User, 1),
        Err(ActionError::InvalidInput)
    );
}

#[test]
fn a_stored_answer_reads_back_as_the_provider_that_wrote_it() {
    for created in [
        answer("demo-project"),
        CreatedTicket::Jira(crate::CreatedJiraTicket {
            id: "bau-1".into(),
            key: "BAU-1".into(),
            url: String::new(),
        }),
    ] {
        let json = serde_json::to_string(&created).unwrap();
        assert_eq!(
            serde_json::from_str::<CreatedTicket>(&json).unwrap(),
            created
        );
    }
    // An answer of Jira written before OpenProject could create has no project.
    let old = r#"{"id":"bau-1","key":"BAU-1","url":""}"#;
    assert!(matches!(
        serde_json::from_str::<CreatedTicket>(old).unwrap(),
        CreatedTicket::Jira(_)
    ));
}

use super::*;
use crate::model::{Kind, Person, Priority, Source, Sprint, SprintState};
use crate::{
    CreatedJiraTicket, CreatedTicket, NewTicket, RequiredFieldInput, RequiredFieldValue,
    TicketProvider,
};

fn answer(id: &str, key: &str) -> Option<CreatedTicket> {
    Some(CreatedTicket::Jira(CreatedJiraTicket {
        id: id.into(),
        key: key.into(),
        url: "https://acme.atlassian.net/browse/BAU-999".into(),
    }))
}

/// A new Jira ticket as the dialog sends it.
fn jira(project: &str, title: &str, created: Option<CreatedTicket>) -> NewTicket {
    NewTicket {
        provider: Some(TicketProvider::Jira),
        project: project.into(),
        issue_type: Some(" Task ".into()),
        title: title.into(),
        description: "  Steps to reproduce  ".into(),
        created,
        ..NewTicket::default()
    }
}

fn create(project: &str, title: &str, created: Option<CreatedTicket>) -> Action {
    Action::CreateTicket(Box::new(jira(project, title, created)))
}

#[test]
fn a_created_ticket_is_booked_at_the_top_and_counts_as_synced() {
    let mut w = ws();
    w.apply(
        create("BAU", "  Login fails  ", answer("bau-999", "BAU-999")),
        Actor::User,
        42,
    )
    .unwrap();
    let item = &w.items[0];
    assert_eq!(item.id, "bau-999");
    assert_eq!(item.key, "BAU-999");
    assert_eq!(item.source, Source::Jira);
    assert_eq!(item.kind, Kind::Ticket);
    assert_eq!(item.title, "Login fails");
    assert_eq!(item.description, "Steps to reproduce");
    assert_eq!(item.issue_type.as_deref(), Some("Task"));
    assert_eq!(item.reporter.as_deref(), Some(crate::model::ME_MARK));
    assert_eq!(item.updated_ms, Some(42));
    assert_eq!(
        item.url.as_deref(),
        Some("https://acme.atlassian.net/browse/BAU-999")
    );
    assert!(w.sync.is_synced("bau-999"), "later moves go to Jira");
    assert!(item.sprint.is_none(), "a new ticket starts in the backlog");
}

#[test]
fn without_jiras_answer_nothing_is_booked() {
    let mut w = ws();
    let before = w.clone();
    assert_eq!(
        w.apply(create("BAU", "Login fails", None), Actor::User, 1),
        Err(ActionError::NeedsBackend)
    );
    assert_eq!(w, before);
}

#[test]
fn empty_texts_bad_keys_and_foreign_answers_are_refused() {
    let mut w = ws();
    for action in [
        create("BAU", "   ", answer("bau-999", "BAU-999")),
        create("bau-1", "Login fails", answer("bau-999", "BAU-999")),
        create("BAU", "Login fails", answer("web-3", "WEB-3")),
        create("BAU", "Login fails", answer(" ", "BAU-999")),
        Action::CreateTicket(Box::new(NewTicket {
            issue_type: Some(" ".into()),
            ..jira("BAU", "Login fails", answer("bau-999", "BAU-999"))
        })),
        Action::CreateTicket(Box::new(NewTicket {
            issue_type: None,
            ..jira("BAU", "Login fails", answer("bau-999", "BAU-999"))
        })),
    ] {
        assert_eq!(
            w.apply(action.clone(), Actor::User, 1),
            Err(ActionError::InvalidInput),
            "{action:?}"
        );
    }
}

#[test]
fn the_same_answer_twice_books_one_ticket() {
    let mut w = ws();
    let action = create("BAU", "Login fails", answer("bau-999", "BAU-999"));
    w.apply(action.clone(), Actor::User, 1).unwrap();
    assert_eq!(w.apply(action, Actor::User, 2), Err(ActionError::Unchanged));
    assert_eq!(w.items.iter().filter(|i| i.id == "bau-999").count(), 1);
}

/// `create` with the optional choices of the dialog.
fn with_choices(sprint: Option<Sprint>, assignee: Option<Person>) -> Action {
    Action::CreateTicket(Box::new(NewTicket {
        iteration: sprint,
        assignee,
        priority: Some(Priority::Highest),
        ..jira("BAU", "Login fails", answer("bau-999", "BAU-999"))
    }))
}

fn sprint(id: &str, name: &str, state: SprintState) -> Sprint {
    Sprint {
        id: id.into(),
        name: name.into(),
        state,
        start: String::new(),
        end: String::new(),
    }
}

#[test]
fn the_choices_are_checked_but_left_to_their_own_actions() {
    let mut w = ws();
    w.apply(
        with_choices(
            Some(sprint("31", "Refinement", SprintState::Future)),
            Some(Person::me()),
        ),
        Actor::User,
        1,
    )
    .unwrap();
    let item = w.item("bau-999").unwrap();
    assert!(item.sprint.is_none());
    assert_eq!(item.owner, Person::nobody());
    assert_eq!(item.priority, Priority::default());
}

#[test]
fn a_choice_the_new_ticket_would_refuse_stops_the_creation() {
    let mut w = ws();
    let before = w.clone();
    for bad in [
        sprint("26", "Last", SprintState::Closed),
        sprint("", "No ID", SprintState::Future),
        sprint("31", "  ", SprintState::Future),
    ] {
        assert_eq!(
            w.apply(with_choices(Some(bad.clone()), None), Actor::User, 1),
            Err(ActionError::InvalidInput),
            "{bad:?}"
        );
    }
    assert_eq!(
        w.apply(
            with_choices(None, Some(Person::new(" ", ""))),
            Actor::User,
            1
        ),
        Err(ActionError::UnknownPerson(" ".into()))
    );
    assert_eq!(w, before);
}

#[test]
fn an_action_without_the_choices_still_reads() {
    let old = r#"{"CreateJiraTicket":{"project":"BAU","issue_type":"Task","summary":"Title"}}"#;
    let action: Action = serde_json::from_str(old).unwrap();
    let Action::CreateTicket(new) = action else {
        panic!("the old name reads as the new action");
    };
    assert_eq!(new.title, "Title");
    assert_eq!(new.issue_type.as_deref(), Some("Task"));
    assert_eq!(
        (new.iteration, new.assignee, new.priority, new.provider),
        (None, None, None, None)
    );
}

fn with_fields(fields: &[(&str, RequiredFieldInput)]) -> Action {
    Action::CreateTicket(Box::new(NewTicket {
        issue_type: Some("Epic".into()),
        description: String::new(),
        fields: fields
            .iter()
            .map(|(id, value)| RequiredFieldValue {
                id: (*id).into(),
                value: value.clone(),
            })
            .collect(),
        ..jira("BAU", "Login", answer("bau-999", "BAU-999"))
    }))
}

#[test]
fn filled_in_fields_of_every_kind_are_accepted() {
    let action = with_fields(&[
        (
            "customfield_10011",
            RequiredFieldInput::Text("Login".into()),
        ),
        ("environment", RequiredFieldInput::Paragraph("a\nb".into())),
        (
            "customfield_10012",
            RequiredFieldInput::Number(" -2.5 ".into()),
        ),
        (
            "customfield_10013",
            RequiredFieldInput::Option("10200".into()),
        ),
    ]);
    ws().apply(action, Actor::User, 1).unwrap();
}

#[test]
fn empty_values_and_bad_field_ids_are_refused() {
    let text = || RequiredFieldInput::Text("x".into());
    let mut w = ws();
    let before = w.clone();
    for fields in [
        vec![("customfield_1", RequiredFieldInput::Text("  ".into()))],
        vec![("customfield_1", RequiredFieldInput::Paragraph("\n".into()))],
        vec![("customfield_1", RequiredFieldInput::Option(String::new()))],
        vec![("customfield_1", RequiredFieldInput::Number("many".into()))],
        vec![("customfield_1", RequiredFieldInput::Number("inf".into()))],
        vec![("customfield_1", RequiredFieldInput::Number("2,5".into()))],
        vec![("", text())],
        vec![("custom field", text())],
        vec![("1field", text())],
        vec![("project", text())],
        vec![("summary", text())],
        vec![("customfield_1", text()), ("customfield_1", text())],
    ] {
        assert_eq!(
            w.apply(with_fields(&fields), Actor::User, 1),
            Err(ActionError::InvalidInput),
            "{fields:?}"
        );
    }
    assert_eq!(w, before);
}

#[test]
fn an_action_without_fields_still_reads() {
    let action: Action = serde_json::from_str(
        r#"{"CreateJiraTicket":{"project":"BAU","issue_type":"Task","summary":"x"}}"#,
    )
    .unwrap();
    assert!(matches!(
        action,
        Action::CreateTicket(new) if new.fields.is_empty()
    ));
}

fn project_issue() -> NewTicket {
    NewTicket {
        provider: Some(TicketProvider::GitHubProjects),
        project: "PVT_demo".into(),
        title: "Login fails".into(),
        repo: Some("acme/app".into()),
        ..NewTicket::default()
    }
}

#[test]
fn what_a_provider_does_not_take_stops_the_creation() {
    let mut w = ws();
    let before = w.clone();
    let sprint = Some(sprint("31", "Refinement", SprintState::Future));
    let refused = [
        // GitHub Projects has no issue types, no required fields and no sprints.
        NewTicket {
            issue_type: Some("Bug".into()),
            ..project_issue()
        },
        NewTicket {
            fields: vec![RequiredFieldValue {
                id: "customfield_1".into(),
                value: RequiredFieldInput::Text("x".into()),
            }],
            ..project_issue()
        },
        NewTicket {
            iteration: sprint.clone(),
            ..project_issue()
        },
        // Jira has no repository and no starting status.
        NewTicket {
            repo: Some("acme/app".into()),
            ..jira("BAU", "Login fails", None)
        },
        NewTicket {
            status: Some(crate::model::TicketStatus::Review),
            ..jira("BAU", "Login fails", None)
        },
    ];
    for new in refused {
        assert_eq!(
            w.apply(Action::CreateTicket(Box::new(new.clone())), Actor::User, 1),
            Err(ActionError::NotOffered),
            "{new:?}"
        );
    }
    // GitHub Projects needs its repository.
    let no_repo = NewTicket {
        repo: None,
        ..project_issue()
    };
    assert_eq!(
        w.apply(Action::CreateTicket(Box::new(no_repo)), Actor::User, 1),
        Err(ActionError::InvalidInput)
    );
    assert_eq!(w, before);
}

#[test]
fn assignee_and_priority_are_taken_by_both_providers() {
    let mut w = ws();
    // The choices pass; the project the workspace does not know is what stops this one.
    let issue = crate::CreatedIssue {
        repo: "acme/app".into(),
        number: 1,
        content_id: "I_1".into(),
        item_id: "PVTI_1".into(),
        url: String::new(),
    };
    let new = NewTicket {
        assignee: Some(Person::me()),
        priority: Some(Priority::High),
        created: Some(CreatedTicket::GitHubIssue(issue)),
        ..project_issue()
    };
    assert!(matches!(
        w.apply(Action::CreateTicket(Box::new(new)), Actor::User, 1),
        Err(ActionError::UnknownField(_))
    ));
}

#[test]
fn without_a_provider_the_backend_has_to_decide() {
    let mut w = ws();
    let new = NewTicket {
        provider: None,
        ..jira("BAU", "Login fails", answer("bau-999", "BAU-999"))
    };
    assert_eq!(
        w.apply(Action::CreateTicket(Box::new(new)), Actor::User, 1),
        Err(ActionError::NeedsBackend)
    );
}

#[test]
fn an_answer_of_the_other_provider_is_not_booked() {
    let mut w = ws();
    let issue = crate::CreatedIssue {
        repo: "acme/app".into(),
        number: 1,
        content_id: "I_1".into(),
        item_id: "PVTI_1".into(),
        url: String::new(),
    };
    let new = NewTicket {
        created: Some(CreatedTicket::GitHubIssue(issue)),
        ..jira("BAU", "Login fails", None)
    };
    assert_eq!(
        w.apply(Action::CreateTicket(Box::new(new)), Actor::User, 1),
        Err(ActionError::InvalidInput)
    );
}

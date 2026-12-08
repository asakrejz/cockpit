use super::*;
use crate::model::{Kind, Source};
use crate::{CreatedJiraTicket, JiraFieldInput, JiraFieldValue};

fn answer(id: &str, key: &str) -> Option<CreatedJiraTicket> {
    Some(CreatedJiraTicket {
        id: id.into(),
        key: key.into(),
        url: "https://acme.atlassian.net/browse/BAU-999".into(),
    })
}

fn create(project: &str, summary: &str, created: Option<CreatedJiraTicket>) -> Action {
    Action::CreateJiraTicket {
        project: project.into(),
        issue_type: " Task ".into(),
        summary: summary.into(),
        description: "  Steps to reproduce  ".into(),
        created,
        fields: Vec::new(),
    }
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
        Action::CreateJiraTicket {
            project: "BAU".into(),
            issue_type: " ".into(),
            summary: "Login fails".into(),
            description: String::new(),
            created: answer("bau-999", "BAU-999"),
            fields: Vec::new(),
        },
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

fn with_fields(fields: &[(&str, JiraFieldInput)]) -> Action {
    Action::CreateJiraTicket {
        project: "BAU".into(),
        issue_type: "Epic".into(),
        summary: "Login".into(),
        description: String::new(),
        created: answer("bau-999", "BAU-999"),
        fields: fields
            .iter()
            .map(|(id, value)| JiraFieldValue {
                id: (*id).into(),
                value: value.clone(),
            })
            .collect(),
    }
}

#[test]
fn filled_in_fields_of_every_kind_are_accepted() {
    let action = with_fields(&[
        ("customfield_10011", JiraFieldInput::Text("Login".into())),
        ("environment", JiraFieldInput::Paragraph("a\nb".into())),
        ("customfield_10012", JiraFieldInput::Number(" -2.5 ".into())),
        ("customfield_10013", JiraFieldInput::Option("10200".into())),
    ]);
    ws().apply(action, Actor::User, 1).unwrap();
}

#[test]
fn empty_values_and_bad_field_ids_are_refused() {
    let text = || JiraFieldInput::Text("x".into());
    let mut w = ws();
    let before = w.clone();
    for fields in [
        vec![("customfield_1", JiraFieldInput::Text("  ".into()))],
        vec![("customfield_1", JiraFieldInput::Paragraph("\n".into()))],
        vec![("customfield_1", JiraFieldInput::Option(String::new()))],
        vec![("customfield_1", JiraFieldInput::Number("many".into()))],
        vec![("customfield_1", JiraFieldInput::Number("inf".into()))],
        vec![("customfield_1", JiraFieldInput::Number("2,5".into()))],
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
        Action::CreateJiraTicket { fields, .. } if fields.is_empty()
    ));
}

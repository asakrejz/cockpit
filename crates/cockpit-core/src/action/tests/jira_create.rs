use super::*;
use crate::CreatedJiraTicket;
use crate::model::{Kind, Source};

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
    assert_eq!(
        w.apply(action, Actor::User, 2),
        Err(ActionError::Unchanged)
    );
    assert_eq!(w.items.iter().filter(|i| i.id == "bau-999").count(), 1);
}

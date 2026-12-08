//! Edits of a Jira ticket (assignee, priority, title and description): which call they become
//! and what that call sends.

use super::*;
use crate::jira::dto::{AllowedValue, AssignableUser};
use cockpit_core::Priority;

fn edit(item: &str, title: &str, description: &str) -> Action {
    Action::EditTicket {
        item: item.into(),
        title: title.into(),
        description: description.into(),
    }
}

fn assign(item: &str, person: Person) -> Action {
    Action::AssignTicket {
        item: item.into(),
        person,
    }
}

fn prio(item: &str, priority: Priority) -> Action {
    Action::SetPriority {
        item: item.into(),
        priority,
    }
}

fn call(edit: JiraEdit) -> Result<Option<Outbound>, PlanError> {
    Ok(Some(Outbound::Ticket(TicketCall::Jira(JiraCall::Edit {
        key: "ABC-1".into(),
        edit,
    }))))
}

#[test]
fn the_assignee_of_a_synced_jira_ticket_goes_to_jira() {
    let w = ws();
    assert_eq!(
        plan(&w, assign("abc-1", Person::nobody()), &all()),
        call(JiraEdit::Assign(JiraAssignee::Nobody))
    );
    assert_eq!(
        plan(&w, assign("abc-1", Person::me()), &all()),
        call(JiraEdit::Assign(JiraAssignee::Me))
    );
    // A named person is looked up among the people of the ticket's project.
    assert_eq!(
        plan(
            &w,
            assign("abc-1", Person::new(" Ada Lovelace ", "AL")),
            &all()
        ),
        call(JiraEdit::Assign(JiraAssignee::Named {
            name: "Ada Lovelace".into(),
            project: "ABC".into(),
        }))
    );
}

#[test]
fn the_priority_of_a_synced_jira_ticket_goes_to_jira() {
    assert_eq!(
        plan(&ws(), prio("abc-1", Priority::High), &all()),
        call(JiraEdit::Priority(Priority::High))
    );
}

#[test]
fn only_the_changed_fields_go_to_jira() {
    let w = ws();
    // The title of the ticket is "Avatar Größe", its description is empty.
    assert_eq!(
        plan(&w, edit("abc-1", " New title ", ""), &all()),
        call(JiraEdit::Fields {
            summary: Some("New title".into()),
            description: None,
        })
    );
    // An unchanged title is not sent, so Jira keeps it as it is.
    assert_eq!(
        plan(&w, edit("abc-1", "Avatar Größe", " Text\n"), &all()),
        call(JiraEdit::Fields {
            summary: None,
            description: Some("Text".into()),
        })
    );
    assert_eq!(
        plan(&w, edit("abc-1", "Avatar Größe", ""), &all()),
        Ok(None)
    );
}

#[test]
fn without_jira_or_sync_the_edits_stay_local() {
    let w = ws();
    let no_jira = Targets {
        tickets: None,
        ..all()
    };
    for a in [
        assign("abc-1", Person::nobody()),
        prio("abc-1", Priority::Low),
        edit("abc-1", "Other", ""),
    ] {
        assert_eq!(plan(&w, a.clone(), &no_jira), Ok(None), "{a:?}");
        // The sample data never goes out.
        let demo = cockpit_core::demo::workspace();
        let mut demo_action = a;
        if let Action::AssignTicket { item, .. }
        | Action::SetPriority { item, .. }
        | Action::EditTicket { item, .. } = &mut demo_action
        {
            *item = "bau150".into();
        }
        assert_eq!(plan(&demo, demo_action, &all()), Ok(None));
    }
    // A pull request is no Jira ticket.
    assert_eq!(plan(&w, prio("gh-a-x-7", Priority::Low), &all()), Ok(None));
}

#[test]
fn the_assignee_request_names_the_account_or_null() {
    let to = jira_assignee_request("ABC-1", Some("dummy-account-1"));
    assert_eq!(
        (to.method, to.path.as_str(), to.body),
        (
            "PUT",
            "/rest/api/3/issue/ABC-1/assignee",
            Some(json!({"accountId": "dummy-account-1"}))
        )
    );
    assert_eq!(
        jira_assignee_request("ABC-1", None).body,
        Some(json!({"accountId": null}))
    );
}

#[test]
fn the_priority_request_sets_the_priority_by_id() {
    let r = jira_priority_request("ABC-1", "2");
    assert_eq!(
        (r.method, r.path.as_str(), r.body),
        (
            "PUT",
            "/rest/api/3/issue/ABC-1",
            Some(json!({"fields": {"priority": {"id": "2"}}}))
        )
    );
}

#[test]
fn the_fields_request_sends_only_what_is_given() {
    let title = jira_fields_request("ABC-1", Some("New"), None);
    assert_eq!(
        (title.method, title.path.as_str(), title.body),
        (
            "PUT",
            "/rest/api/3/issue/ABC-1",
            Some(json!({"fields": {"summary": "New"}}))
        )
    );
    let both = jira_fields_request("ABC-1", Some("New"), Some("One\n\nTwo"));
    assert_eq!(
        both.body,
        Some(json!({"fields": {
            "summary": "New",
            "description": {"type": "doc", "version": 1, "content": [
                {"type": "paragraph", "content": [{"type": "text", "text": "One"}]},
                {"type": "paragraph", "content": [{"type": "text", "text": "Two"}]}
            ]}
        }}))
    );
    // An empty description empties the field.
    assert_eq!(
        jira_fields_request("ABC-1", None, Some("")).body,
        Some(json!({"fields": {"description": null}}))
    );
}

#[test]
fn the_first_allowed_priority_with_the_meaning_wins() {
    let allowed: Vec<AllowedValue> = serde_json::from_value(json!([
        {"id": "1", "name": "Blocker"},
        {"id": "2", "name": "Highest"},
        {"id": "3", "name": "Major"},
        {"id": "4", "name": "Low"}
    ]))
    .unwrap();
    // "Blocker" and "Highest" both mean the highest priority: Jira's order decides.
    assert_eq!(
        choose_priority(&allowed, Priority::Highest).map(|v| v.id.as_str()),
        Some("1")
    );
    assert_eq!(
        choose_priority(&allowed, Priority::Low).map(|v| v.id.as_str()),
        Some("4")
    );
    assert!(choose_priority(&allowed, Priority::Lowest).is_none());
}

#[test]
fn medium_prefers_its_own_name_to_an_unknown_one() {
    // An unknown name counts as medium; "Medium" itself still wins when Jira offers it.
    let allowed: Vec<AllowedValue> = serde_json::from_value(json!([
        {"id": "7", "name": "Urgent"},
        {"id": "3", "name": "Medium"}
    ]))
    .unwrap();
    assert_eq!(
        choose_priority(&allowed, Priority::Medium).map(|v| v.id.as_str()),
        Some("3")
    );
    // Without it, the unknown name is what the sync shows as medium, so it is taken.
    assert_eq!(
        choose_priority(&allowed[..1], Priority::Medium).map(|v| v.id.as_str()),
        Some("7")
    );
}

#[test]
fn an_account_needs_exactly_one_person_with_the_name() {
    let users: Vec<AssignableUser> = serde_json::from_value(json!([
        {"accountId": "dummy-1", "displayName": "Ada Lovelace"},
        {"accountId": "dummy-2", "displayName": "Ada Lovelace-King"},
        {"accountId": "dummy-3", "displayName": "Sam Doe"},
        {"accountId": "dummy-4", "displayName": "Sam Doe "}
    ]))
    .unwrap();
    assert_eq!(choose_account(&users, " Ada Lovelace"), Ok("dummy-1"));
    // A name that only starts the same is no hit; Cockpit does not guess.
    assert_eq!(choose_account(&users, "Ada"), Err(NoAccount::None));
    assert_eq!(choose_account(&users, "Sam Doe"), Err(NoAccount::Several));
}

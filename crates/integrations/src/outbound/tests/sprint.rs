//! Moving a Jira ticket between sprints: which call it becomes and what that call sends.

use super::*;
use cockpit_core::{Sprint, SprintState};

fn to(id: &str) -> Option<Sprint> {
    Some(Sprint {
        id: id.into(),
        name: "Next".into(),
        state: SprintState::Future,
        start: String::new(),
        end: String::new(),
    })
}

fn move_to(item: &str, sprint: Option<Sprint>) -> Action {
    Action::MoveToSprint {
        item: item.into(),
        sprint,
    }
}

#[test]
fn a_synced_jira_ticket_moves_through_jira() {
    let w = ws();
    assert_eq!(
        plan(&w, move_to("abc-1", to("27")), &all()),
        Ok(Some(Outbound::Ticket(TicketCall::Jira(JiraCall::Sprint {
            key: "ABC-1".into(),
            sprint: Some(27)
        }))))
    );
    // Without Jira nothing goes out.
    let no_jira = Targets {
        tickets: None,
        ..all()
    };
    assert_eq!(plan(&w, move_to("abc-1", to("27")), &no_jira), Ok(None));
    // A pull request has no sprint; the sample data never goes out.
    assert_eq!(plan(&w, move_to("gh-a-x-7", None), &all()), Ok(None));
    let demo = cockpit_core::demo::workspace();
    assert_eq!(plan(&demo, move_to("bau150", to("27")), &all()), Ok(None));
}

#[test]
fn the_request_sets_the_sprint_field_or_empties_it() {
    let into = sprint_field_request("ABC-1", "customfield_10020", Some(27));
    assert_eq!(
        (into.method, into.path.as_str(), into.body),
        (
            "PUT",
            "/rest/api/3/issue/ABC-1",
            Some(json!({"fields": {"customfield_10020": 27}}))
        )
    );
    let back = sprint_field_request("ABC-1", "customfield_10020", None);
    assert_eq!(
        back.body,
        Some(json!({"fields": {"customfield_10020": null}}))
    );
}

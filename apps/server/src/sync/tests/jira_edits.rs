//! Edits of a Jira ticket (assignee, priority, title and description): they go to Jira first
//! and are booked locally only when Jira accepts them.

use super::*;
use cockpit_core::{Person, Priority};

/// A Jira site with one ticket, WEB-7, assigned to me, priority medium.
async fn site() -> MockServer {
    let j = MockServer::start().await;
    get(&j, "/rest/api/3/myself", ok(json!({"accountId": "ich"}))).await;
    let issue = json!({"key": "WEB-7", "fields": {"summary": "Ticket",
        "status": {"name": "To Do", "statusCategory": {"key": "new"}},
        "assignee": {"accountId": "ich", "displayName": "Ich"},
        "priority": {"id": "3", "name": "Medium"},
        "updated": "2024-05-14T10:00:00Z"}});
    get(&j, "/rest/api/3/search/jql", ok(json!({"issues": [issue]}))).await;
    get(
        &j,
        "/rest/api/3/issue/WEB-7/comment",
        ok(json!({"comments": []})),
    )
    .await;
    j
}

async fn synced(j: &MockServer) -> AppState {
    let state = jira_state(&j.uri());
    let (status, _) = action(&state, json!({"SelectJiraProject": {"project": "WEB"}})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = sync(&state).await;
    assert_eq!(status, StatusCode::OK);
    state
}

async fn put(j: &MockServer, at: &str, body: serde_json::Value) {
    Mock::given(method("PUT"))
        .and(path(at))
        .and(wiremock::matchers::body_json(body))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(j)
        .await;
}

#[tokio::test]
async fn edits_go_to_jira_first_and_are_booked_afterwards() {
    let j = site().await;
    get(
        &j,
        "/rest/api/3/user/assignable/search",
        ok(json!([{"accountId": "dummy-acc-1", "displayName": "Ada Lovelace"}])),
    )
    .await;
    get(
        &j,
        "/rest/api/3/issue/WEB-7/editmeta",
        ok(json!({"fields": {"priority": {"allowedValues": [
            {"id": "2", "name": "High"}, {"id": "3", "name": "Medium"}
        ]}}})),
    )
    .await;
    put(
        &j,
        "/rest/api/3/issue/WEB-7/assignee",
        json!({"accountId": "dummy-acc-1"}),
    )
    .await;
    put(
        &j,
        "/rest/api/3/issue/WEB-7",
        json!({"fields": {"priority": {"id": "2"}}}),
    )
    .await;
    put(
        &j,
        "/rest/api/3/issue/WEB-7",
        json!({"fields": {"summary": "Better title"}}),
    )
    .await;
    let state = synced(&j).await;

    let ada = Person::new("Ada Lovelace", "AL");
    for a in [
        json!({"AssignTicket": {"item": "web-7", "person": ada}}),
        json!({"SetPriority": {"item": "web-7", "priority": "High"}}),
        json!({"EditTicket": {"item": "web-7", "title": "Better title", "description": ""}}),
    ] {
        let (status, body) = action(&state, a).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (ws, _) = snapshot(&state).await;
    let ticket = ws.item_by_key("WEB-7").unwrap();
    assert_eq!(ticket.owner.name, "Ada Lovelace");
    assert_eq!(ticket.priority, Priority::High);
    assert_eq!(ticket.title, "Better title");
}

#[tokio::test]
async fn a_refused_edit_changes_nothing_locally() {
    let j = site().await;
    // Nobody in Jira carries the name: nothing is sent.
    get(&j, "/rest/api/3/user/assignable/search", ok(json!([]))).await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/WEB-7"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"errorMessages": [], "errors": {"summary": "Field cannot be set"}}),
        ))
        .expect(1)
        .mount(&j)
        .await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/WEB-7/assignee"))
        .respond_with(ResponseTemplate::new(204))
        .expect(0)
        .mount(&j)
        .await;
    let state = synced(&j).await;

    let ada = Person::new("Ada Lovelace", "AL");
    for a in [
        json!({"AssignTicket": {"item": "web-7", "person": ada}}),
        json!({"EditTicket": {"item": "web-7", "title": "Better title", "description": ""}}),
    ] {
        let (status, _) = action(&state, a).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY);
    }
    let (ws, _) = snapshot(&state).await;
    let ticket = ws.item_by_key("WEB-7").unwrap();
    assert!(ticket.owner.me);
    assert_eq!(ticket.title, "Ticket");
}

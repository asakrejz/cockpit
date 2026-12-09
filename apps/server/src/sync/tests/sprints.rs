//! Sprints of a Jira project: the list for the picker (`GET /api/tickets/iterations`) and moving a
//! ticket, which goes to Jira first and is booked locally afterwards.

use super::*;
use cockpit_core::SprintState;
use cockpit_core::api::IterationsResponse;

/// A Jira site with the sprint field and one ticket, WEB-7, in the active sprint 27.
async fn site() -> MockServer {
    let j = MockServer::start().await;
    get(&j, "/rest/api/3/myself", ok(json!({"accountId": "ich"}))).await;
    get(
        &j,
        "/rest/api/3/field",
        ok(json!([
            {"id": "summary", "name": "Summary", "schema": {"type": "string"}},
            {"id": "customfield_10020", "name": "Sprint",
             "schema": {"type": "array", "custom": "com.pyxis.greenhopper.jira:gh-sprint"}}
        ])),
    )
    .await;
    let issue = json!({"key": "WEB-7", "fields": {"summary": "Ticket",
        "status": {"name": "To Do", "statusCategory": {"key": "new"}},
        "assignee": {"accountId": "ich", "displayName": "Ich"},
        "updated": "2024-05-14T10:00:00Z",
        "customfield_10020": [{"id": 27, "name": "Sprint 27", "state": "active"}]}});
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
    let (status, _) = action(&state, json!({"SelectProject": {"project": "WEB"}})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = sync(&state).await;
    assert_eq!(status, StatusCode::OK);
    state
}

async fn sprints(state: &AppState, project: &str) -> (StatusCode, String) {
    let req = request("GET", &format!("/api/tickets/iterations?project={project}"))
        .body(Body::empty())
        .unwrap();
    send_request(state, req).await
}

#[tokio::test]
async fn the_picker_lists_the_boards_sprints_and_a_move_goes_to_jira_first() {
    let j = site().await;
    get(
        &j,
        "/rest/agile/1.0/board",
        ok(json!({"values": [{"id": 3, "name": "WEB board", "type": "scrum"}]})),
    )
    .await;
    get(
        &j,
        "/rest/agile/1.0/board/3/sprint",
        ok(json!({"values": [
            {"id": 27, "name": "Sprint 27", "state": "active"},
            {"id": 28, "name": "Sprint 28", "state": "future"},
            {"id": 31, "name": "Refinement", "state": "future"}
        ]})),
    )
    .await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/WEB-7"))
        .and(wiremock::matchers::body_json(
            json!({"fields": {"customfield_10020": 31}}),
        ))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&j)
        .await;
    let state = synced(&j).await;
    let (ws, _) = snapshot(&state).await;
    assert_eq!(
        ws.item_by_key("WEB-7").unwrap().open_sprint().unwrap().id,
        "27"
    );

    let (status, body) = sprints(&state, "WEB").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let answer: IterationsResponse = serde_json::from_str(&body).unwrap();
    assert!(answer.active && answer.complete);
    let names: Vec<&str> = answer.iterations.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Sprint 27", "Sprint 28", "Refinement"]);

    let target = answer.iterations[2].clone();
    let (status, body) = action(
        &state,
        json!({"MoveToSprint": {"item": "web-7", "sprint": target}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (ws, _) = snapshot(&state).await;
    let now = ws.item_by_key("WEB-7").unwrap().open_sprint().unwrap();
    assert_eq!(
        (now.id.as_str(), now.name.as_str(), now.state),
        ("31", "Refinement", SprintState::Future)
    );
}

#[tokio::test]
async fn a_refused_move_changes_nothing_locally() {
    let j = site().await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/WEB-7"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"errorMessages": [], "errors": {"customfield_10020": "Sprint is closed"}}),
        ))
        .expect(1)
        .mount(&j)
        .await;
    let state = synced(&j).await;
    let (status, _) = action(
        &state,
        json!({"MoveToSprint": {"item": "web-7", "sprint": null}}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    let (ws, _) = snapshot(&state).await;
    assert_eq!(
        ws.item_by_key("WEB-7").unwrap().open_sprint().unwrap().id,
        "27"
    );
}

#[tokio::test]
async fn without_access_to_the_boards_the_synced_sprints_remain() {
    let j = site().await;
    get(
        &j,
        "/rest/agile/1.0/board",
        ResponseTemplate::new(401).set_body_string("scope does not match"),
    )
    .await;
    let state = synced(&j).await;
    let (status, body) = sprints(&state, "WEB").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let answer: IterationsResponse = serde_json::from_str(&body).unwrap();
    assert!(answer.active && !answer.complete);
    let names: Vec<&str> = answer.iterations.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["Sprint 27"]);
    assert!(!body.contains("jira-geheim"));
}

#[tokio::test]
async fn the_sprint_list_needs_jira_and_a_project_key() {
    let state = state(Sources::default(), false);
    let (status, body) = sprints(&state, "WEB").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<IterationsResponse>(&body).unwrap(),
        IterationsResponse::default()
    );
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    let (status, _) = sprints(&state, "WEB%26x%3D1").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(j.received_requests().await.unwrap().is_empty());
}

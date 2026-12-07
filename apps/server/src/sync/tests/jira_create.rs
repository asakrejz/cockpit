//! A new Jira ticket: the issue types for the dialog (`GET /api/jira/issue-types`) and creating
//! the ticket, which goes to Jira first and is booked locally with Jira's key afterwards.

use super::*;
use cockpit_core::api::JiraIssueTypesResponse;

async fn issue_types(state: &AppState, project: &str) -> (StatusCode, String) {
    let req = request("GET", &format!("/api/jira/issue-types?project={project}"))
        .body(Body::empty())
        .unwrap();
    send_request(state, req).await
}

fn create(summary: &str) -> serde_json::Value {
    json!({"CreateJiraTicket": {
        "project": "WEB",
        "issue_type": "Bug",
        "summary": summary,
        "description": "Steps",
        // What the browser sends here is never booked.
        "created": {"id": "web-1", "key": "WEB-1", "url": ""}
    }})
}

#[tokio::test]
async fn the_dialog_gets_the_issue_types_of_the_project() {
    let j = MockServer::start().await;
    get(
        &j,
        "/rest/api/3/project/WEB",
        ok(json!({"key": "WEB", "issueTypes": [
            {"id": "1", "name": "Task", "subtask": false},
            {"id": "2", "name": "Sub-task", "subtask": true}
        ]})),
    )
    .await;
    let state = jira_state(&j.uri());
    let (status, body) = issue_types(&state, "WEB").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let answer: JiraIssueTypesResponse = serde_json::from_str(&body).unwrap();
    assert!(answer.active);
    let names: Vec<&str> = answer.types.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Task"]);
}

#[tokio::test]
async fn the_issue_types_need_jira_and_a_project_key() {
    let state = state(Sources::default(), false);
    let (status, body) = issue_types(&state, "WEB").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<JiraIssueTypesResponse>(&body).unwrap(),
        JiraIssueTypesResponse::default()
    );
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    let (status, _) = issue_types(&state, "WEB%26x%3D1").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(j.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_new_ticket_is_created_in_jira_and_booked_with_jiras_key() {
    let j = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .and(wiremock::matchers::body_partial_json(json!({"fields": {
            "project": {"key": "WEB"},
            "issuetype": {"name": "Bug"},
            "summary": "Login fails"
        }})))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({"id": "10500", "key": "WEB-42"})),
        )
        .expect(1)
        .mount(&j)
        .await;
    let state = jira_state(&j.uri());
    let (status, body) = action(&state, create("Login fails")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (ws, _) = snapshot(&state).await;
    let item = ws.item_by_key("WEB-42").expect("booked with Jira's key");
    assert_eq!(item.id, "web-42");
    assert_eq!(item.title, "Login fails");
    assert!(ws.sync.is_synced("web-42"));
    assert!(
        ws.item_by_key("WEB-1").is_none(),
        "the browser's answer is dropped"
    );
}

#[tokio::test]
async fn an_empty_summary_never_reaches_jira() {
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    let (status, _) = action(&state, create("   ")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(j.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_refused_ticket_books_nothing_and_says_why() {
    let j = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"errorMessages": [], "errors": {"priority": "Priority is required."}}),
        ))
        .expect(1)
        .mount(&j)
        .await;
    let state = jira_state(&j.uri());
    let before = snapshot(&state).await.0.items.len();
    let (status, body) = action(&state, create("Login fails")).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(body.contains("Priority is required"), "{body}");
    assert_eq!(snapshot(&state).await.0.items.len(), before);
}

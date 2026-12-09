//! The required fields of a new Jira ticket: what the dialog gets
//! (`GET /api/tickets/create-fields`) and how the filled in values reach Jira.

use super::*;
use cockpit_core::api::{RequiredFieldKind, RequiredFieldsResponse};

async fn create_fields(state: &AppState, query: &str) -> (StatusCode, String) {
    let req = request("GET", &format!("/api/tickets/create-fields?{query}"))
        .body(Body::empty())
        .unwrap();
    send_request(state, req).await
}

fn create(value: &str) -> serde_json::Value {
    json!({"CreateTicket": {
        "project": "WEB",
        "issue_type": "Epic",
        "summary": "Login",
        "fields": [{"id": "customfield_10011", "value": {"Text": value}}]
    }})
}

#[tokio::test]
async fn the_dialog_gets_the_required_fields() {
    let j = MockServer::start().await;
    get(
        &j,
        "/rest/api/3/issue/createmeta/WEB/issuetypes/10000",
        ok(json!({"startAt": 0, "total": 2, "fields": [
            {"fieldId": "summary", "name": "Summary", "required": true,
             "schema": {"type": "string"}},
            {"fieldId": "customfield_10011", "name": "Epic Name", "required": true,
             "schema": {"type": "string"}}
        ]})),
    )
    .await;
    let state = jira_state(&j.uri());
    let (status, body) = create_fields(&state, "project=WEB&issue_type=10000").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let answer: RequiredFieldsResponse = serde_json::from_str(&body).unwrap();
    assert!(answer.active);
    assert_eq!(answer.fields.len(), 1);
    assert_eq!(answer.fields[0].name, "Epic Name");
    assert_eq!(answer.fields[0].kind, RequiredFieldKind::Text);
}

#[tokio::test]
async fn the_required_fields_need_jira_a_project_key_and_a_numeric_issue_type() {
    let state = state(Sources::default(), false);
    let (status, body) = create_fields(&state, "project=WEB&issue_type=10000").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<RequiredFieldsResponse>(&body).unwrap(),
        RequiredFieldsResponse::default()
    );
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    for query in [
        "project=WEB%26x%3D1&issue_type=10000",
        "project=WEB&issue_type=Epic",
        "project=WEB&issue_type=1%2F..",
        "project=WEB",
    ] {
        let (status, body) = create_fields(&state, query).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{query}: {body}");
    }
    assert!(j.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn the_filled_in_fields_reach_jira() {
    let j = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .and(wiremock::matchers::body_partial_json(json!({"fields": {
            "summary": "Login",
            "customfield_10011": "Sign-in"
        }})))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({"id": "10500", "key": "WEB-42"})),
        )
        .expect(1)
        .mount(&j)
        .await;
    let state = jira_state(&j.uri());
    let (status, body) = action(&state, create("Sign-in")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(snapshot(&state).await.0.item_by_key("WEB-42").is_some());
}

#[tokio::test]
async fn an_empty_required_value_never_reaches_jira() {
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    let (status, _) = action(&state, create("  ")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(j.received_requests().await.unwrap().is_empty());
}

//! Jira: the open sprints of a project's boards (Agile API, read only) and moving a ticket into
//! a sprint or the backlog through the sprint field, against a mock server.

use cockpit_core::SprintState;
use cockpit_i18n::Lang;
use cockpit_integrations::jira::JiraClient;
use cockpit_integrations::outbound::Outbound;
use cockpit_integrations::{Error, Secret};
use serde_json::json;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "dummy-jira-token";

fn jira(server: &MockServer) -> JiraClient {
    JiraClient::new(&server.uri(), "dev@acme.example", Secret::new(TOKEN)).unwrap()
}

async fn answer(s: &MockServer, at: &str, response: ResponseTemplate) {
    Mock::given(method("GET"))
        .and(path(at))
        .respond_with(response)
        .mount(s)
        .await;
}

fn json_ok(body: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

#[tokio::test]
async fn the_open_sprints_of_every_board_come_in_jiras_order() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board"))
        .and(query_param("projectKeyOrId", "ACME"))
        .respond_with(json_ok(json!({"values": [
            {"id": 3, "name": "ACME Scrum", "type": "scrum"},
            {"id": 4, "name": "ACME Kanban", "type": "kanban"}
        ]})))
        .expect(1)
        .mount(&s)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board/3/sprint"))
        .and(query_param("state", "active,future"))
        .respond_with(json_ok(json!({"isLast": true, "values": [
            {"id": 27, "name": "Sprint 27", "state": "active",
             "startDate": "2026-11-25T08:00:00.000Z", "endDate": "2026-12-09T16:00:00.000Z"},
            {"id": 28, "name": " Sprint 28 ", "state": "future"},
            {"id": 31, "name": "Refinement", "state": "future"},
            {"id": 99, "name": "Odd", "state": "something"}
        ]})))
        .expect(1)
        .mount(&s)
        .await;
    // A Kanban board has no sprints: Jira says so with 400, and the board is skipped.
    answer(
        &s,
        "/rest/agile/1.0/board/4/sprint",
        ResponseTemplate::new(400)
            .set_body_json(json!({"errorMessages": ["The board does not support sprints"]})),
    )
    .await;

    let sprints = jira(&s).open_sprints("ACME").await.unwrap();
    let seen: Vec<(&str, &str, SprintState)> = sprints
        .iter()
        .map(|s| (s.id.as_str(), s.name.as_str(), s.state))
        .collect();
    assert_eq!(
        seen,
        [
            ("27", "Sprint 27", SprintState::Active),
            ("28", "Sprint 28", SprintState::Future),
            ("31", "Refinement", SprintState::Future),
        ]
    );
    assert_eq!(sprints[0].start, "2026-11-25T08:00:00.000Z");
    // Only reading calls went out.
    for r in s.received_requests().await.unwrap() {
        assert_eq!(r.method.as_str(), "GET", "{}", r.url);
    }
}

#[tokio::test]
async fn boards_that_cannot_be_read_are_an_error_for_the_caller() {
    let s = MockServer::start().await;
    answer(
        &s,
        "/rest/agile/1.0/board",
        ResponseTemplate::new(401).set_body_string("scope does not match"),
    )
    .await;
    let error = jira(&s).open_sprints("ACME").await.unwrap_err();
    assert_eq!(error, Error::NotSignedIn);
}

#[tokio::test]
async fn a_broken_project_key_asks_nothing() {
    let s = MockServer::start().await;
    let error = jira(&s).open_sprints("ACME&x=1").await.unwrap_err();
    assert_eq!(
        error.msg().render(Lang::En),
        "Invalid project key: ACME&x=1"
    );
    assert!(s.received_requests().await.unwrap().is_empty());
}

fn sprint_fields() -> serde_json::Value {
    json!([
        {"id": "summary", "name": "Summary", "schema": {"type": "string"}},
        {"id": "customfield_10020", "name": "Sprint",
         "schema": {"type": "array", "custom": "com.pyxis.greenhopper.jira:gh-sprint"}}
    ])
}

#[tokio::test]
async fn a_ticket_moves_into_a_sprint_and_back_through_the_sprint_field() {
    let s = MockServer::start().await;
    answer(&s, "/rest/api/3/field", json_ok(sprint_fields())).await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/ACME-7"))
        .and(body_json(json!({"fields": {"customfield_10020": 31}})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&s)
        .await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/ACME-7"))
        .and(body_json(json!({"fields": {"customfield_10020": null}})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&s)
        .await;
    let client = jira(&s);
    client
        .execute(&Outbound::JiraSprint {
            key: "ACME-7".into(),
            sprint: Some(31),
        })
        .await
        .unwrap();
    client
        .execute(&Outbound::JiraSprint {
            key: "ACME-7".into(),
            sprint: None,
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn without_a_sprint_field_nothing_is_written() {
    let s = MockServer::start().await;
    answer(
        &s,
        "/rest/api/3/field",
        json_ok(json!([{"id": "summary", "name": "Summary"}])),
    )
    .await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(204))
        .expect(0)
        .mount(&s)
        .await;
    let error = jira(&s).sprint_set("ACME-7", Some(31)).await.unwrap_err();
    assert_eq!(
        error.msg().render(Lang::De),
        "Diese Jira-Seite hat kein Sprint-Feld (kein Jira Software)"
    );
}

#[tokio::test]
async fn a_refused_move_keeps_jiras_reason_and_never_the_key() {
    let s = MockServer::start().await;
    answer(&s, "/rest/api/3/field", json_ok(sprint_fields())).await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errorMessages": [],
            "errors": {"customfield_10020": format!("Sprint closed ({TOKEN})")}
        })))
        .mount(&s)
        .await;
    let error = jira(&s).sprint_set("ACME-7", Some(26)).await.unwrap_err();
    assert!(matches!(error, Error::Rejected(_)), "{error:?}");
    assert!(!error.to_string().contains(TOKEN), "{error}");
}

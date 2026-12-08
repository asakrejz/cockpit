//! Jira: the issue types of a project (read only) and creating a ticket, against a mock server.

use cockpit_i18n::Lang;
use cockpit_integrations::jira::{JiraClient, create_ticket_body};
use cockpit_integrations::{Error, Secret};
use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "dummy-jira-token";

fn jira(server: &MockServer) -> JiraClient {
    JiraClient::new(&server.uri(), "dev@acme.example", Secret::new(TOKEN))
        .unwrap()
        .with_site(Some("https://acme.atlassian.net"))
}

#[tokio::test]
async fn the_issue_types_leave_out_sub_tasks_and_doubles() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/project/ACME"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "key": "ACME",
            "issueTypes": [
                {"id": "10001", "name": "Task", "subtask": false},
                {"id": "10002", "name": "Bug", "subtask": false},
                {"id": "10003", "name": "Sub-task", "subtask": true},
                {"id": "10004", "name": "task"}
            ]
        })))
        .expect(1)
        .mount(&s)
        .await;
    let types = jira(&s).issue_types("ACME").await.unwrap();
    let names: Vec<&str> = types.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Task", "Bug"]);
    assert_eq!(types[0].id, "10001");
}

#[tokio::test]
async fn a_bad_project_key_never_reaches_jira() {
    let s = MockServer::start().await;
    let client = jira(&s);
    assert!(matches!(
        client.issue_types("acme/x").await,
        Err(Error::Coded(_))
    ));
    assert!(matches!(
        client
            .create_ticket("A CME", "Task", "Title", "", &[])
            .await,
        Err(Error::Coded(_))
    ));
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn creating_sends_project_type_summary_and_description_and_books_the_key() {
    let s = MockServer::start().await;
    let expected = create_ticket_body("ACME", "Bug", "Login fails", "Steps:\n1. Open", &[]);
    assert_eq!(expected["fields"]["project"]["key"], "ACME");
    assert_eq!(expected["fields"]["issuetype"]["name"], "Bug");
    assert_eq!(expected["fields"]["description"]["type"], "doc");
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .and(body_json(&expected))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "id": "10500",
            "key": "ACME-77",
            "self": "https://acme.atlassian.net/rest/api/3/issue/10500"
        })))
        .expect(1)
        .mount(&s)
        .await;
    let created = jira(&s)
        .create_ticket("ACME", " Bug ", " Login fails ", "Steps:\n1. Open", &[])
        .await
        .unwrap();
    assert_eq!(created.key, "ACME-77");
    assert_eq!(
        created.id, "acme-77",
        "the same ID the sync gives the ticket"
    );
    assert_eq!(created.url, "https://acme.atlassian.net/browse/ACME-77");
}

#[tokio::test]
async fn an_empty_description_is_left_out() {
    let body = create_ticket_body("ACME", "Task", "Title", "  ", &[]);
    assert!(body["fields"].get("description").is_none());
}

#[tokio::test]
async fn a_refusal_names_jiras_reason_and_never_the_key() {
    let s = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errorMessages": [],
            "errors": {"customfield_10011": "Epic Name is required."}
        })))
        .mount(&s)
        .await;
    let error = jira(&s)
        .create_ticket("ACME", "Epic", "Title", "", &[])
        .await
        .unwrap_err();
    let text = error.msg().render(Lang::En);
    assert!(text.contains("Epic Name is required"), "{text}");
    assert!(!text.contains(TOKEN), "{text}");
}

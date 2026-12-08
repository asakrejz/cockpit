//! Jira: edits of a ticket (assignee, priority, title and description) go to Jira, against a
//! mock server.

use cockpit_core::Priority;
use cockpit_i18n::Lang;
use cockpit_integrations::jira::JiraClient;
use cockpit_integrations::outbound::{JiraAssignee, JiraEdit, Outbound};
use cockpit_integrations::{Error, Secret};
use serde_json::json;
use wiremock::matchers::{body_json, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TOKEN: &str = "dummy-jira-token";

fn jira(server: &MockServer) -> JiraClient {
    JiraClient::new(&server.uri(), "dev@acme.example", Secret::new(TOKEN)).unwrap()
}

fn json_ok(body: serde_json::Value) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

fn edit(key: &str, edit: JiraEdit) -> Outbound {
    Outbound::JiraEdit {
        key: key.into(),
        edit,
    }
}

/// No `PUT` may reach the server.
async fn no_writes(s: &MockServer) {
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(204))
        .expect(0)
        .mount(s)
        .await;
}

async fn assignable(s: &MockServer, users: serde_json::Value) {
    Mock::given(method("GET"))
        .and(path("/rest/api/3/user/assignable/search"))
        .and(query_param("project", "ACME"))
        .and(query_param("query", "Ada Lovelace"))
        .respond_with(json_ok(users))
        .mount(s)
        .await;
}

fn named() -> JiraEdit {
    JiraEdit::Assign(JiraAssignee::Named {
        name: "Ada Lovelace".into(),
        project: "ACME".into(),
    })
}

#[tokio::test]
async fn a_named_person_is_assigned_by_the_account_jira_knows() {
    let s = MockServer::start().await;
    assignable(
        &s,
        json!([
            {"accountId": "dummy-acc-1", "displayName": "Ada Lovelace", "active": true,
             "accountType": "atlassian"},
            {"accountId": "dummy-acc-2", "displayName": "Ada Lovelace-King", "active": true}
        ]),
    )
    .await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/ACME-7/assignee"))
        .and(body_json(json!({"accountId": "dummy-acc-1"})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&s)
        .await;
    jira(&s).execute(&edit("ACME-7", named())).await.unwrap();
}

#[tokio::test]
async fn me_and_nobody_need_no_search() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/myself"))
        .respond_with(json_ok(
            json!({"accountId": "dummy-me", "displayName": "Me"}),
        ))
        .expect(1)
        .mount(&s)
        .await;
    for account in [json!("dummy-me"), json!(null)] {
        Mock::given(method("PUT"))
            .and(path("/rest/api/3/issue/ACME-7/assignee"))
            .and(body_json(json!({ "accountId": account })))
            .respond_with(ResponseTemplate::new(204))
            .expect(1)
            .mount(&s)
            .await;
    }
    let client = jira(&s);
    for who in [JiraAssignee::Me, JiraAssignee::Nobody] {
        client
            .execute(&edit("ACME-7", JiraEdit::Assign(who)))
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn without_exactly_one_account_nobody_is_assigned() {
    // Nobody of that name: Cockpit does not guess and sends nothing.
    let s = MockServer::start().await;
    assignable(
        &s,
        json!([{"accountId": "dummy-acc-2", "displayName": "Ada Lovelace-King"}]),
    )
    .await;
    no_writes(&s).await;
    let error = jira(&s)
        .execute(&edit("ACME-7", named()))
        .await
        .unwrap_err();
    assert_eq!(
        error.msg().render(Lang::En),
        "Jira has no one called \"Ada Lovelace\" who can take ACME-7"
    );

    // Two of that name: which one is meant cannot be told.
    let s = MockServer::start().await;
    assignable(
        &s,
        json!([
            {"accountId": "dummy-acc-1", "displayName": "Ada Lovelace"},
            {"accountId": "dummy-acc-3", "displayName": "Ada Lovelace"}
        ]),
    )
    .await;
    no_writes(&s).await;
    let error = jira(&s)
        .execute(&edit("ACME-7", named()))
        .await
        .unwrap_err();
    assert_eq!(
        error.msg().render(Lang::De),
        "In Jira heißen mehrere Personen „Ada Lovelace“. Weise ACME-7 direkt in Jira zu."
    );
}

fn editmeta(priority: serde_json::Value) -> ResponseTemplate {
    json_ok(json!({"fields": {
        "summary": {"required": true},
        "priority": priority
    }}))
}

#[tokio::test]
async fn the_priority_goes_out_by_the_id_jira_allows() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/ACME-7/editmeta"))
        .respond_with(editmeta(json!({"allowedValues": [
            {"id": "1", "name": "Highest"},
            {"id": "2", "name": "High"},
            {"id": "3", "name": "Medium"}
        ]})))
        .mount(&s)
        .await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/ACME-7"))
        .and(body_json(json!({"fields": {"priority": {"id": "2"}}})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&s)
        .await;
    let client = jira(&s);
    client
        .execute(&edit("ACME-7", JiraEdit::Priority(Priority::High)))
        .await
        .unwrap();
    // A priority the ticket's scheme does not offer is not sent.
    let error = client
        .priority_set("ACME-7", Priority::Lowest)
        .await
        .unwrap_err();
    assert_eq!(
        error.msg().render(Lang::En),
        "Jira offers no priority \"Lowest\" for ACME-7"
    );
}

#[tokio::test]
async fn a_priority_the_key_may_not_edit_is_not_sent() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/ACME-7/editmeta"))
        .respond_with(json_ok(json!({"fields": {"summary": {}}})))
        .mount(&s)
        .await;
    no_writes(&s).await;
    let error = jira(&s)
        .priority_set("ACME-7", Priority::High)
        .await
        .unwrap_err();
    assert_eq!(
        error.msg().render(Lang::De),
        "In Jira darfst du die Priorität von ACME-7 nicht ändern"
    );
}

#[tokio::test]
async fn title_and_description_go_out_as_summary_and_adf() {
    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/ACME-7"))
        .and(body_json(json!({"fields": {
            "summary": "New title",
            "description": {"type": "doc", "version": 1, "content": [
                {"type": "paragraph", "content": [
                    {"type": "text", "text": "First"},
                    {"type": "hardBreak"},
                    {"type": "text", "text": "Second"}
                ]}
            ]}
        }})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&s)
        .await;
    jira(&s)
        .execute(&edit(
            "ACME-7",
            JiraEdit::Fields {
                summary: Some("New title".into()),
                description: Some("First\nSecond".into()),
            },
        ))
        .await
        .unwrap();
}

#[tokio::test]
async fn a_refused_edit_keeps_jiras_reason_and_never_the_key() {
    let s = MockServer::start().await;
    Mock::given(method("PUT"))
        .respond_with(ResponseTemplate::new(400).set_body_json(json!({
            "errorMessages": [],
            "errors": {"summary": format!("Field cannot be set ({TOKEN})")}
        })))
        .mount(&s)
        .await;
    let error = jira(&s)
        .execute(&edit(
            "ACME-7",
            JiraEdit::Fields {
                summary: Some("New".into()),
                description: None,
            },
        ))
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Rejected(_)), "{error:?}");
    assert!(!error.to_string().contains(TOKEN), "{error}");
}

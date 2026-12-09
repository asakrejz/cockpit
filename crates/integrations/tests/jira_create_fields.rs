//! Jira: the required fields of a new ticket (read only) and how their values go into the body,
//! against a mock server.

use cockpit_core::api::{RequiredFieldKind, RequiredFieldOption};
use cockpit_core::{RequiredFieldInput, RequiredFieldValue};
use cockpit_integrations::jira::{JiraClient, create_ticket_body};
use cockpit_integrations::{Error, Secret};
use serde_json::{Value, json};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PATH: &str = "/rest/api/3/issue/createmeta/ACME/issuetypes/10000";
const TYPES: &str = "com.atlassian.jira.plugin.system.customfieldtypes";

fn jira(server: &MockServer) -> JiraClient {
    JiraClient::new(
        &server.uri(),
        "dev@acme.example",
        Secret::new("dummy-jira-token"),
    )
    .unwrap()
}

fn required(id: &str, name: &str, schema: Value) -> Value {
    json!({"fieldId": id, "key": id, "name": name, "required": true,
           "hasDefaultValue": false, "schema": schema})
}

async fn page(s: &MockServer, start: usize, body: Value) {
    Mock::given(method("GET"))
        .and(path(PATH))
        .and(query_param("startAt", start.to_string()))
        .and(query_param("maxResults", "50"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .expect(1)
        .mount(s)
        .await;
}

#[tokio::test]
async fn only_required_fields_without_default_and_not_the_own_ones_come_back() {
    let s = MockServer::start().await;
    let own = ["project", "issuetype", "summary", "description", "reporter"];
    let mut fields: Vec<Value> = own
        .iter()
        .map(|id| required(id, id, json!({"type": "string"})))
        .collect();
    let mut optional = required("customfield_1", "Optional", json!({"type": "string"}));
    optional["required"] = json!(false);
    let mut defaulted = required("priority", "Priority", json!({"type": "priority"}));
    defaulted["hasDefaultValue"] = json!(true);
    fields.extend([optional, defaulted]);
    fields.push(required(
        "customfield_10011",
        "Epic Name",
        json!({"type": "string", "custom": "com.pyxis.greenhopper.jira:gh-epic-label"}),
    ));
    page(&s, 0, json!({"startAt": 0, "total": 8, "fields": fields})).await;

    let found = jira(&s).create_fields("ACME", "10000").await.unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].id, "customfield_10011");
    assert_eq!(found[0].name, "Epic Name");
    assert_eq!(found[0].kind, RequiredFieldKind::Text);
}

#[tokio::test]
async fn every_page_is_read() {
    let s = MockServer::start().await;
    let text = |id: &str| required(id, id, json!({"type": "string"}));
    page(
        &s,
        0,
        json!({"startAt": 0, "total": 3, "fields": [text("customfield_1"), text("customfield_2")]}),
    )
    .await;
    page(
        &s,
        2,
        json!({"startAt": 2, "total": 3, "fields": [text("customfield_3")]}),
    )
    .await;
    let found = jira(&s).create_fields("ACME", "10000").await.unwrap();
    let ids: Vec<&str> = found.iter().map(|f| f.id.as_str()).collect();
    assert_eq!(ids, ["customfield_1", "customfield_2", "customfield_3"]);
}

#[tokio::test]
async fn is_last_ends_the_pages() {
    let s = MockServer::start().await;
    let one = required("customfield_1", "One", json!({"type": "string"}));
    page(&s, 0, json!({"isLast": false, "values": [one]})).await;
    page(&s, 1, json!({"isLast": true, "values": []})).await;
    let found = jira(&s).create_fields("ACME", "10000").await.unwrap();
    assert_eq!(found.len(), 1);
}

#[tokio::test]
async fn the_kinds_follow_the_schema() {
    let s = MockServer::start().await;
    let custom =
        |kind: &str, name: &str| json!({"type": kind, "custom": format!("{TYPES}:{name}")});
    let mut choice = required("customfield_4", "Team", custom("option", "select"));
    choice["allowedValues"] = json!([{"id": "1", "value": "Web"}, {"id": "2", "value": "App"}]);
    let mut priority = required("priority", "Priority", json!({"type": "priority"}));
    priority["allowedValues"] = json!([{"id": "3", "name": "Medium"}]);
    let fields = json!([
        required("customfield_1", "Line", custom("string", "textfield")),
        required("customfield_2", "Long", custom("string", "textarea")),
        required("customfield_3", "Points", custom("number", "float")),
        choice,
        priority,
        required(
            "environment",
            "Environment",
            json!({"type": "string", "system": "environment"})
        ),
        required("customfield_5", "Owner", custom("user", "userpicker")),
        required(
            "components",
            "Components",
            json!({"type": "array", "items": "component", "system": "components"})
        ),
        required("customfield_6", "Empty list", custom("option", "select")),
    ]);
    page(&s, 0, json!({"total": 9, "fields": fields})).await;

    let found = jira(&s).create_fields("ACME", "10000").await.unwrap();
    let option = |id: &str, name: &str| RequiredFieldOption {
        id: id.into(),
        name: name.into(),
    };
    let unsupported = |name: &str| RequiredFieldKind::Unsupported(name.into());
    let kinds: Vec<RequiredFieldKind> = found.into_iter().map(|f| f.kind).collect();
    assert_eq!(
        kinds,
        [
            RequiredFieldKind::Text,
            RequiredFieldKind::Paragraph,
            RequiredFieldKind::Number,
            RequiredFieldKind::Choice(vec![option("1", "Web"), option("2", "App")]),
            RequiredFieldKind::Choice(vec![option("3", "Medium")]),
            RequiredFieldKind::Paragraph,
            unsupported("userpicker"),
            unsupported("array"),
            unsupported("select"),
        ]
    );
}

#[tokio::test]
async fn bad_keys_issue_types_and_field_ids_are_never_sent() {
    let s = MockServer::start().await;
    let client = jira(&s);
    for (project, issue_type) in [
        ("acme/x", "10000"),
        ("ACME", ""),
        ("ACME", "10000/../x"),
        ("ACME", "Task"),
    ] {
        assert!(
            matches!(
                client.create_fields(project, issue_type).await,
                Err(Error::Coded(_))
            ),
            "{project} {issue_type}"
        );
    }
    let takeover = [RequiredFieldValue {
        id: "project".into(),
        value: RequiredFieldInput::Text("OTHER".into()),
    }];
    assert!(matches!(
        client
            .create_ticket("ACME", "Task", "Title", "", &takeover)
            .await,
        Err(Error::Coded(_))
    ));
    assert!(s.received_requests().await.unwrap().is_empty());
}

#[test]
fn values_go_into_the_body_by_their_kind() {
    let value = |id: &str, value| RequiredFieldValue {
        id: id.into(),
        value,
    };
    let body = create_ticket_body(
        "ACME",
        "Epic",
        "Title",
        "",
        &[
            value("customfield_1", RequiredFieldInput::Text(" Login ".into())),
            value(
                "customfield_2",
                RequiredFieldInput::Paragraph("Steps".into()),
            ),
            value("customfield_3", RequiredFieldInput::Number(" 3 ".into())),
            value("customfield_4", RequiredFieldInput::Number("2.5".into())),
            value("customfield_5", RequiredFieldInput::Option("10200".into())),
        ],
    );
    let fields = &body["fields"];
    assert_eq!(fields["customfield_1"], json!("Login"));
    assert_eq!(fields["customfield_2"]["type"], "doc");
    assert_eq!(fields["customfield_3"], json!(3));
    assert_eq!(fields["customfield_4"], json!(2.5));
    assert_eq!(fields["customfield_5"], json!({"id": "10200"}));
    assert_eq!(fields["project"]["key"], "ACME");
}

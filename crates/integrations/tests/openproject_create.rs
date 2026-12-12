//! OpenProject: a new work package (types, required fields, people, the create call) against
//! replayed answers (`tests/fixtures/op_*.json`, written from the public API documentation,
//! never recorded from a real instance).

use cockpit_core::api::{RequiredFieldKind, RequiredFieldOption};
use cockpit_core::{
    CreatedTicket, NewTicket, RequiredFieldInput, RequiredFieldValue, TicketProvider, Workspace,
};
use cockpit_integrations::openproject::OpenProjectClient;
use cockpit_integrations::tickets::AssignScope;
use cockpit_integrations::{Error, OpenProjectService, Secret, TicketService};
use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("fixtures/", $name))
    };
}

fn reply(status: u16, text: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(text.to_string(), "application/hal+json")
}

fn service(s: &MockServer) -> OpenProjectService {
    OpenProjectService {
        client: OpenProjectClient::new(&s.uri(), Secret::new("dummy-key")).unwrap(),
        projects: Vec::new(),
    }
}

async fn instance() -> MockServer {
    let s = MockServer::start().await;
    for (verb, p, text) in [
        (
            "GET",
            "/api/v3/projects/demo-project/types",
            fixture!("op_types_demo.json"),
        ),
        ("GET", "/api/v3/users/me", fixture!("op_me.json")),
        (
            "GET",
            "/api/v3/projects/demo-project/available_assignees",
            fixture!("op_assignees_demo.json"),
        ),
        (
            "POST",
            "/api/v3/projects/demo-project/work_packages/form",
            fixture!("op_form_create.json"),
        ),
    ] {
        Mock::given(method(verb))
            .and(path(p))
            .respond_with(reply(200, text))
            .mount(&s)
            .await;
    }
    s
}

fn field(id: &str, value: RequiredFieldInput) -> RequiredFieldValue {
    RequiredFieldValue {
        id: id.into(),
        value,
    }
}

fn new_ticket(fields: Vec<RequiredFieldValue>) -> NewTicket {
    NewTicket {
        provider: Some(TicketProvider::OpenProject),
        project: "demo-project".into(),
        issue_type: Some("Task".into()),
        title: " Add an export button ".into(),
        description: "Users want a CSV export.".into(),
        fields,
        ..NewTicket::default()
    }
}

#[tokio::test]
async fn the_types_of_a_project_come_with_their_numbers_each_name_once() {
    let s = instance().await;
    let types = TicketService::OpenProject(service(&s))
        .issue_types("demo-project")
        .await
        .unwrap();
    let list: Vec<(&str, &str)> = types
        .iter()
        .map(|t| (t.id.as_str(), t.name.as_str()))
        .collect();
    assert_eq!(list, [("1", "Task"), ("7", "Bug")]);
}

#[tokio::test]
async fn the_required_fields_are_those_without_a_default_and_unknown_kinds_are_named() {
    let s = instance().await;
    let fields = TicketService::OpenProject(service(&s))
        .required_fields("demo-project", "1")
        .await
        .unwrap();
    let list: Vec<(&str, &str)> = fields
        .iter()
        .map(|f| (f.id.as_str(), f.name.as_str()))
        .collect();
    // Subject, type, status and priority are the dialog's or have a default; the optional
    // ones and the start date are not asked. Custom fields come in the order of their numbers.
    assert_eq!(
        list,
        [
            ("customField1", "Customer"),
            ("customField2", "Area"),
            ("customField3", "Deadline"),
            ("customField10", "Impact"),
            ("customField11", "Effort"),
        ]
    );
    assert_eq!(fields[0].kind, RequiredFieldKind::Text);
    assert_eq!(
        fields[1].kind,
        RequiredFieldKind::Choice(vec![
            RequiredFieldOption {
                id: "/api/v3/custom_options/31".into(),
                name: "Frontend".into()
            },
            RequiredFieldOption {
                id: "/api/v3/custom_options/32".into(),
                name: "Backend".into()
            },
        ])
    );
    // A date is a kind Cockpit cannot fill in: it is named, which blocks creating.
    assert_eq!(
        fields[2].kind,
        RequiredFieldKind::Unsupported("Date".into())
    );
    assert_eq!(fields[3].kind, RequiredFieldKind::Paragraph);
    assert_eq!(fields[4].kind, RequiredFieldKind::Number);
}

#[tokio::test]
async fn the_form_is_asked_for_the_type_and_a_bad_type_never_reaches_openproject() {
    let s = instance().await;
    let svc = TicketService::OpenProject(service(&s));
    svc.required_fields("demo-project", "1").await.unwrap();
    let requests = s.received_requests().await.unwrap();
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&requests[0].body).unwrap(),
        json!({"_links": {"type": {"href": "/api/v3/types/1"}}})
    );
    for bad in ["", "1/../2", "Task"] {
        let e = svc.required_fields("demo-project", bad).await.unwrap_err();
        assert!(matches!(e, Error::Coded(_)), "{bad}: {e:?}");
    }
    let e = svc.required_fields("demo/project", "1").await.unwrap_err();
    assert!(matches!(e, Error::Config(_)), "{e:?}");
    assert_eq!(s.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn the_people_of_a_project_are_filtered_by_name_and_you_come_as_yourself() {
    let s = instance().await;
    let svc = TicketService::OpenProject(service(&s));
    let scope = AssignScope {
        project: "demo-project",
        repo: "",
    };
    let people = svc.assignable(&scope, "lo").await.unwrap();
    assert_eq!(people.len(), 1);
    assert!(people[0].me, "{people:?}");
    let people = svc.assignable(&scope, "GRACE").await.unwrap();
    assert_eq!(people.len(), 2);
    assert!(people.iter().all(|p| !p.me && p.name == "Grace Hopper"));
    assert_eq!(svc.assignable(&scope, "").await.unwrap().len(), 5);
}

#[tokio::test]
async fn creating_sends_subject_description_type_and_the_fields_and_books_the_answer() {
    let s = instance().await;
    Mock::given(method("POST"))
        .and(path("/api/v3/projects/demo-project/work_packages"))
        .and(body_json(json!({
            "subject": "Add an export button",
            "description": {"raw": "Users want a CSV export."},
            "customField1": "ACME GmbH",
            "customField10": {"raw": "Blocks the audit"},
            "customField11": 2.5,
            "_links": {
                "type": {"href": "/api/v3/types/1"},
                "customField2": {"href": "/api/v3/custom_options/32"}
            }
        })))
        .respond_with(reply(201, fixture!("op_work_package_created.json")))
        .expect(1)
        .mount(&s)
        .await;
    let fields = vec![
        field(
            "customField1",
            RequiredFieldInput::Text(" ACME GmbH ".into()),
        ),
        field(
            "customField2",
            RequiredFieldInput::Option("/api/v3/custom_options/32".into()),
        ),
        field(
            "customField10",
            RequiredFieldInput::Paragraph("Blocks the audit".into()),
        ),
        field("customField11", RequiredFieldInput::Number("2.5".into())),
    ];
    let made = TicketService::OpenProject(service(&s))
        .create(&new_ticket(fields), &Workspace::default())
        .await
        .unwrap();
    assert_eq!(
        made.ticket.item(),
        ("op-205".to_string(), "OP-205".to_string())
    );
    let CreatedTicket::OpenProject(made) = &made.ticket else {
        panic!("not an OpenProject answer: {made:?}");
    };
    assert_eq!(made.key, "OP-205");
    // The entry has the ID the next sync gives it, so the sync finds it instead of adding a second.
    assert_eq!(made.id, "op-205");
    assert_eq!(made.url, format!("{}/work_packages/205", s.uri()));
    assert_eq!(
        (made.project.id.as_str(), made.project.name.as_str()),
        ("demo-project", "Demo project")
    );
}

#[tokio::test]
async fn a_refusal_of_openproject_creates_nothing_and_says_why() {
    let s = instance().await;
    Mock::given(method("POST"))
        .and(path("/api/v3/projects/demo-project/work_packages"))
        .respond_with(reply(
            422,
            r#"{"_type":"Error","message":"Customer can't be blank."}"#,
        ))
        .mount(&s)
        .await;
    let e = TicketService::OpenProject(service(&s))
        .create(&new_ticket(Vec::new()), &Workspace::default())
        .await
        .unwrap_err();
    assert_eq!(e.rejection(), Some("Customer can't be blank."));
}

#[tokio::test]
async fn fields_cockpit_does_not_own_and_unknown_types_are_refused_before_the_call() {
    let s = instance().await;
    Mock::given(method("POST"))
        .and(path("/api/v3/projects/demo-project/work_packages"))
        .respond_with(reply(201, fixture!("op_work_package_created.json")))
        .expect(0)
        .mount(&s)
        .await;
    let svc = TicketService::OpenProject(service(&s));
    let known = Workspace::default();
    // A field that is no custom field could replace the subject or the status.
    for bad in [
        field("subject", RequiredFieldInput::Text("x".into())),
        field("lockVersion", RequiredFieldInput::Number("1".into())),
        field("customField1", RequiredFieldInput::Text(String::new())),
        field(
            "customField2",
            RequiredFieldInput::Option("https://evil.example/x".into()),
        ),
    ] {
        let e = svc
            .create(&new_ticket(vec![bad.clone()]), &known)
            .await
            .unwrap_err();
        assert!(matches!(e, Error::Coded(_)), "{bad:?}: {e:?}");
    }
    let mut unknown = new_ticket(Vec::new());
    unknown.issue_type = Some("Epic".into());
    let e = svc.create(&unknown, &known).await.unwrap_err();
    assert!(matches!(e, Error::Coded(_)), "{e:?}");
    let mut untyped = new_ticket(Vec::new());
    untyped.issue_type = None;
    assert!(svc.create(&untyped, &known).await.is_err());
}

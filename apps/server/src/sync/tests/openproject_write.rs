//! OpenProject through the server: a change of a work package goes to OpenProject first and is
//! booked after, and a new work package is created there with its follow-up steps. wiremock only;
//! the answers are the replayed fixtures of the integrations tests.

use super::openproject::{instance, openproject_state};
use super::*;
use cockpit_core::{Priority, TicketStatus};

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!(
            "../../../../../crates/integrations/tests/fixtures/",
            $name
        ))
    };
}

fn hal(status: u16, text: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(text.to_string(), "application/hal+json")
}

/// The reads and the form a change of the work package 101 or the new 205 needs.
async fn with_forms(op: &MockServer) {
    for (id, wp) in [
        ("101", fixture!("op_work_package_101.json")),
        ("205", fixture!("op_work_package_created.json")),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/api/v3/work_packages/{id}")))
            .respond_with(hal(200, wp))
            .mount(op)
            .await;
        Mock::given(method("POST"))
            .and(path(format!("/api/v3/work_packages/{id}/form")))
            .respond_with(hal(200, fixture!("op_form_101.json")))
            .mount(op)
            .await;
    }
}

/// What reached OpenProject with something other than `GET`, in order.
async fn writes(op: &MockServer) -> Vec<String> {
    op.received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.method.as_str() != "GET")
        .filter(|r| !r.url.path().ends_with("/form"))
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect()
}

async fn synced() -> (MockServer, AppState) {
    let op = instance().await;
    with_forms(&op).await;
    let st = openproject_state(&op.uri(), true);
    sync(&st).await;
    (op, st)
}

#[tokio::test]
async fn a_status_change_goes_to_openproject_first_and_is_booked_after() {
    let (op, st) = synced().await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/101"))
        .and(wiremock::matchers::body_json(json!({
            "lockVersion": 4, "_links": {"status": {"href": "/api/v3/statuses/9"}}
        })))
        .respond_with(hal(200, fixture!("op_work_package_101.json")))
        .expect(1)
        .mount(&op)
        .await;
    let (status, body) = action(
        &st,
        json!({"SetStatus": {"item": "op-101", "status": "Review"}}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        snapshot(&st).await.0.item("op-101").unwrap().status,
        TicketStatus::Review
    );
}

#[tokio::test]
async fn a_refused_change_books_nothing_and_shows_the_reason_of_openproject() {
    let (op, st) = synced().await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/101"))
        .respond_with(hal(422, fixture!("op_error_invalid.json")))
        .expect(1)
        .mount(&op)
        .await;
    let before = snapshot(&st).await.0.item("op-101").unwrap().status;
    let (status, body) = action(
        &st,
        json!({"SetStatus": {"item": "op-101", "status": "Review"}}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{body}");
    assert!(body.contains("no valid transition exists"), "{body}");
    assert_eq!(snapshot(&st).await.0.item("op-101").unwrap().status, before);
}

fn new_work_package() -> serde_json::Value {
    json!({"CreateTicket": {
        "project": "demo-project",
        "issue_type": "Task",
        "title": "Add an export button",
        "description": "Users want a CSV export.",
        "iteration": {"id": "8", "name": "Release 2.0", "state": "future"},
        "assignee": cockpit_core::Person::me(),
        "priority": "High",
        // What the browser sends here is never booked.
        "created": {"id": "op-1", "key": "OP-1", "url": "", "project": {"id": "demo-project", "name": ""}}
    }})
}

/// The calls a new work package needs besides the follow-up steps.
async fn can_create(op: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/api/v3/projects/demo-project/types"))
        .respond_with(hal(200, fixture!("op_types_demo.json")))
        .mount(op)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/v3/projects/demo-project/work_packages"))
        .respond_with(hal(201, fixture!("op_work_package_created.json")))
        .expect(1)
        .mount(op)
        .await;
}

#[tokio::test]
async fn a_new_work_package_is_created_and_the_choices_follow_one_after_another() {
    let (op, st) = synced().await;
    can_create(&op).await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/205"))
        .respond_with(hal(200, fixture!("op_work_package_created.json")))
        .mount(&op)
        .await;
    let (status, body) = action(&st, new_work_package()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        writes(&op).await,
        [
            "POST /api/v3/projects/demo-project/work_packages",
            "PATCH /api/v3/work_packages/205",
            "PATCH /api/v3/work_packages/205",
            "PATCH /api/v3/work_packages/205",
        ]
    );
    let (ws, _) = snapshot(&st).await;
    let item = ws
        .item_by_key("OP-205")
        .expect("booked with OpenProject's key");
    assert_eq!(item.id, "op-205");
    assert_eq!(item.project(), Some("demo-project"));
    assert!(ws.sync.is_synced("op-205"));
    assert!(
        ws.item_by_key("OP-1").is_none(),
        "the browser's answer is dropped"
    );
    assert_eq!(item.open_sprint().unwrap().id, "8");
    assert!(item.owner.me);
    assert_eq!(item.priority, Priority::High);
}

#[tokio::test]
async fn a_refused_step_keeps_the_work_package_runs_the_others_and_is_named() {
    let (op, st) = synced().await;
    can_create(&op).await;
    // The version is refused; assignee and priority are taken.
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/205"))
        .and(wiremock::matchers::body_partial_json(
            json!({"_links": {"version": {"href": "/api/v3/versions/8"}}}),
        ))
        .respond_with(hal(
            422,
            r#"{"_type":"Error","message":"Version is invalid."}"#,
        ))
        .expect(1)
        .mount(&op)
        .await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/205"))
        .respond_with(hal(200, fixture!("op_work_package_created.json")))
        .mount(&op)
        .await;
    let (status, body) = action(&st, new_work_package()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let answer: cockpit_core::api::ActionResponse = serde_json::from_str(&body).unwrap();
    let warning =
        serde_json::to_string(&answer.warning.expect("a partial success warning")).unwrap();
    for part in [
        "inbox_new_ticket.incomplete",
        "OP-205",
        "inbox_new_ticket.sprint_failed",
        "Version is invalid.",
    ] {
        assert!(warning.contains(part), "{part}: {body}");
    }
    assert!(
        !warning.contains("assignee_failed") && !warning.contains("priority_failed"),
        "{body}"
    );
    let (ws, revision) = snapshot(&st).await;
    assert_eq!(answer.revision, revision);
    let item = ws.item_by_key("OP-205").expect("the work package stays");
    assert!(item.open_sprint().is_none());
    assert!(item.owner.me);
    assert_eq!(item.priority, Priority::High);
}

#[tokio::test]
async fn what_openproject_does_not_take_never_reaches_it() {
    let (op, st) = synced().await;
    let before = op.received_requests().await.unwrap().len();
    // A repository and a start status belong to GitHub Projects.
    for extra in [json!({"repo": "acme/app"}), json!({"status": "Review"})] {
        let mut a = new_work_package();
        a["CreateTicket"]["created"] = json!(null);
        a["CreateTicket"]
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let (status, body) = action(&st, a).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    // Labels and closing are GitHub's too: refused by the rules, nothing is sent.
    for a in [
        json!({"SetLabel": {"item": "op-101", "label": "bug", "on": true}}),
        json!({"SetIssueClosed": {"item": "op-101", "closed": true}}),
    ] {
        let (status, body) = action(&st, a).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    }
    assert_eq!(op.received_requests().await.unwrap().len(), before);
}

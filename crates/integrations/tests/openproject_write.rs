//! OpenProject: the changes of a work package (status, assignee, priority, version, title and
//! description, comments) against replayed answers (`tests/fixtures/op_*.json`, written from the
//! public API documentation, never recorded from a real instance).

use cockpit_core::{Priority, TicketStatus};
use cockpit_integrations::openproject::OpenProjectClient;
use cockpit_integrations::outbound::{OpenProjectAssignee, OpenProjectCall};
use cockpit_integrations::{Cause, Error, Secret};
use serde_json::{Value, json};
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("fixtures/", $name))
    };
}

fn client(s: &MockServer) -> OpenProjectClient {
    OpenProjectClient::new(&s.uri(), Secret::new("dummy-key")).unwrap()
}

fn reply(status: u16, text: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_raw(text.to_string(), "application/hal+json")
}

async fn answer(s: &MockServer, verb: &str, p: &str, text: &str) {
    Mock::given(method(verb))
        .and(path(p))
        .respond_with(reply(200, text))
        .mount(s)
        .await;
}

/// The work package 101 as it is now (lock version 4) and its form.
async fn instance() -> MockServer {
    let s = MockServer::start().await;
    answer(
        &s,
        "GET",
        "/api/v3/work_packages/101",
        fixture!("op_work_package_101.json"),
    )
    .await;
    answer(
        &s,
        "POST",
        "/api/v3/work_packages/101/form",
        fixture!("op_form_101.json"),
    )
    .await;
    answer(&s, "GET", "/api/v3/statuses", fixture!("op_statuses.json")).await;
    answer(&s, "GET", "/api/v3/users/me", fixture!("op_me.json")).await;
    answer(
        &s,
        "GET",
        "/api/v3/projects/demo-project/available_assignees",
        fixture!("op_assignees_demo.json"),
    )
    .await;
    s
}

/// An update of the work package 101 that OpenProject takes, with exactly this body.
async fn takes_patch(s: &MockServer, body: Value) {
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/101"))
        .and(body_json(body))
        .respond_with(reply(200, fixture!("op_work_package_101.json")))
        .expect(1)
        .mount(s)
        .await;
}

/// How many requests of this kind reached the server.
async fn count(s: &MockServer, verb: &str) -> usize {
    let requests = s.received_requests().await.unwrap();
    requests
        .iter()
        .filter(|r| r.method.as_str() == verb)
        .count()
}

#[tokio::test]
async fn a_status_change_goes_to_the_status_the_workflow_allows_with_the_lock_version() {
    let s = instance().await;
    // In review: the status "In testing" is the allowed one that means it.
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"status": {"href": "/api/v3/statuses/9"}}}),
    )
    .await;
    let c = OpenProjectCall::Status {
        id: 101,
        project: None,
        status: TicketStatus::Review,
    };
    client(&s).execute(&c).await.unwrap();
    // The change was read for its lock version and the form was asked what is allowed.
    assert_eq!(
        count(&s, "GET").await,
        2,
        "the work package and the statuses"
    );
    assert_eq!(count(&s, "POST").await, 1, "the form");
}

#[tokio::test]
async fn done_goes_to_the_closed_status() {
    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"status": {"href": "/api/v3/statuses/12"}}}),
    )
    .await;
    let c = OpenProjectCall::Status {
        id: 101,
        project: None,
        status: TicketStatus::Done,
    };
    client(&s).execute(&c).await.unwrap();
}

#[tokio::test]
async fn a_status_the_workflow_does_not_allow_is_not_sent() {
    let s = instance().await;
    // The form of 101 allows no status that means "open" (New is not among them).
    let c = OpenProjectCall::Status {
        id: 101,
        project: None,
        status: TicketStatus::Open,
    };
    let e = client(&s).execute(&c).await.unwrap_err();
    assert!(matches!(e, Error::Coded(_)), "{e:?}");
    assert_eq!(count(&s, "PATCH").await, 0);
}

#[tokio::test]
async fn a_conflict_reloads_the_work_package_and_sends_the_change_once_more() {
    let s = MockServer::start().await;
    // The first read says 4, the second 5: somebody changed it in between.
    Mock::given(method("GET"))
        .and(path("/api/v3/work_packages/101"))
        .respond_with(reply(200, fixture!("op_work_package_101.json")))
        .up_to_n_times(1)
        .mount(&s)
        .await;
    answer(
        &s,
        "GET",
        "/api/v3/work_packages/101",
        &fixture!("op_work_package_101.json").replace("\"lockVersion\": 4", "\"lockVersion\": 5"),
    )
    .await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/101"))
        .and(body_json(json!({"lockVersion": 4, "subject": "New title"})))
        .respond_with(reply(409, fixture!("op_error_conflict.json")))
        .expect(1)
        .mount(&s)
        .await;
    takes_patch(&s, json!({"lockVersion": 5, "subject": "New title"})).await;
    let c = OpenProjectCall::Fields {
        id: 101,
        subject: Some("New title".into()),
        description: None,
    };
    client(&s).execute(&c).await.unwrap();
    assert_eq!(count(&s, "GET").await, 2);
    assert_eq!(count(&s, "PATCH").await, 2);
}

#[tokio::test]
async fn a_second_conflict_ends_with_the_reason_of_openproject() {
    let s = instance().await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/101"))
        .respond_with(reply(409, fixture!("op_error_conflict.json")))
        .mount(&s)
        .await;
    let c = OpenProjectCall::Fields {
        id: 101,
        subject: Some("New title".into()),
        description: None,
    };
    let e = client(&s).execute(&c).await.unwrap_err();
    assert_eq!(e.cause(), Cause::Rejected);
    assert!(e.rejection().unwrap().contains("integrity of the data"));
    assert_eq!(count(&s, "PATCH").await, 2, "one retry, no more");
}

#[tokio::test]
async fn a_refused_change_says_why_and_is_not_repeated() {
    let s = instance().await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/101"))
        .respond_with(reply(422, fixture!("op_error_invalid.json")))
        .mount(&s)
        .await;
    let c = OpenProjectCall::Version {
        id: 101,
        version: Some(8),
    };
    let e = client(&s).execute(&c).await.unwrap_err();
    // The violations are named, not only "multiple constraints".
    let why = e.rejection().unwrap();
    assert!(
        why.contains("no valid transition") && why.contains("Version is invalid"),
        "{why}"
    );
    assert_eq!(count(&s, "PATCH").await, 1);
}

#[tokio::test]
async fn a_missing_right_shows_the_message_of_openproject() {
    let s = instance().await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/101"))
        .respond_with(reply(403, fixture!("op_error_forbidden.json")))
        .mount(&s)
        .await;
    let c = OpenProjectCall::Priority {
        id: 101,
        priority: Priority::Low,
    };
    let e = client(&s).execute(&c).await.unwrap_err();
    assert_eq!(
        e.rejection(),
        Some("You are not authorized to access this resource.")
    );
    // A 403 without a message stays what it was.
    let s = instance().await;
    Mock::given(method("POST"))
        .and(path("/api/v3/work_packages/101/activities"))
        .respond_with(ResponseTemplate::new(403))
        .mount(&s)
        .await;
    let c = OpenProjectCall::Comment {
        id: 101,
        text: "Hello".into(),
    };
    assert_eq!(
        client(&s).execute(&c).await.unwrap_err(),
        Error::NoPermission
    );
}

#[tokio::test]
async fn the_key_never_shows_in_a_refusal() {
    let s = instance().await;
    Mock::given(method("PATCH"))
        .and(path("/api/v3/work_packages/101"))
        .respond_with(reply(
            422,
            r#"{"_type":"Error","message":"Echo of dummy-key"}"#,
        ))
        .mount(&s)
        .await;
    let c = OpenProjectCall::Fields {
        id: 101,
        subject: Some("x".into()),
        description: None,
    };
    let e = client(&s).execute(&c).await.unwrap_err();
    assert_eq!(e.rejection(), Some("Echo of ***"));
}

#[tokio::test]
async fn a_priority_is_the_allowed_one_that_means_it() {
    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"priority": {"href": "/api/v3/priorities/11"}}}),
    )
    .await;
    let c = OpenProjectCall::Priority {
        id: 101,
        priority: Priority::Highest,
    };
    client(&s).execute(&c).await.unwrap();

    // Medium is "Normal", the name OpenProject gives its default.
    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"priority": {"href": "/api/v3/priorities/10"}}}),
    )
    .await;
    let c = OpenProjectCall::Priority {
        id: 101,
        priority: Priority::Medium,
    };
    client(&s).execute(&c).await.unwrap();

    // No allowed priority is "lowest".
    let c = OpenProjectCall::Priority {
        id: 101,
        priority: Priority::Lowest,
    };
    assert!(matches!(
        client(&s).execute(&c).await.unwrap_err(),
        Error::Coded(_)
    ));
}

#[tokio::test]
async fn a_work_package_moves_into_a_version_and_out_of_it() {
    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"version": {"href": "/api/v3/versions/8"}}}),
    )
    .await;
    let c = OpenProjectCall::Version {
        id: 101,
        version: Some(8),
    };
    client(&s).execute(&c).await.unwrap();

    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"version": {"href": null}}}),
    )
    .await;
    let c = OpenProjectCall::Version {
        id: 101,
        version: None,
    };
    client(&s).execute(&c).await.unwrap();
}

#[tokio::test]
async fn title_and_description_go_out_as_markdown_and_only_those_given() {
    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "subject": "Blank login", "description": {"raw": "## Steps\n\n1. Open"}}),
    )
    .await;
    let c = OpenProjectCall::Fields {
        id: 101,
        subject: Some("Blank login".into()),
        description: Some("## Steps\n\n1. Open".into()),
    };
    client(&s).execute(&c).await.unwrap();

    let s = instance().await;
    takes_patch(&s, json!({"lockVersion": 4, "description": {"raw": ""}})).await;
    let c = OpenProjectCall::Fields {
        id: 101,
        subject: None,
        description: Some(String::new()),
    };
    client(&s).execute(&c).await.unwrap();
}

#[tokio::test]
async fn me_and_nobody_need_no_search_and_a_name_needs_exactly_one_person() {
    let named = |name: &str| OpenProjectAssignee::Named {
        name: name.into(),
        project: "demo-project".into(),
    };
    let assign = |who| OpenProjectCall::Assign { id: 101, who };

    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"assignee": {"href": "/api/v3/users/5"}}}),
    )
    .await;
    client(&s)
        .execute(&assign(OpenProjectAssignee::Me))
        .await
        .unwrap();

    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"assignee": {"href": null}}}),
    )
    .await;
    client(&s)
        .execute(&assign(OpenProjectAssignee::Nobody))
        .await
        .unwrap();

    // A group is a possible assignee too; its address says so.
    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion": 4, "_links": {"assignee": {"href": "/api/v3/groups/20"}}}),
    )
    .await;
    client(&s)
        .execute(&assign(named(" Platform team ")))
        .await
        .unwrap();

    // Nobody of that name, and two of that name: nothing is sent.
    let s = instance().await;
    for name in ["Nobody Here", "Grace Hopper"] {
        let e = client(&s).execute(&assign(named(name))).await.unwrap_err();
        assert!(matches!(e, Error::Coded(_)), "{name}: {e:?}");
    }
    assert_eq!(count(&s, "PATCH").await, 0);
}

#[tokio::test]
async fn a_comment_goes_to_the_activities_of_the_work_package() {
    let s = instance().await;
    Mock::given(method("POST"))
        .and(path("/api/v3/work_packages/101/activities"))
        .and(body_json(
            json!({"comment": {"raw": "Looks good\n\n- done"}}),
        ))
        .respond_with(reply(201, "{}"))
        .expect(1)
        .mount(&s)
        .await;
    let c = OpenProjectCall::Comment {
        id: 101,
        text: "Looks good\n\n- done".into(),
    };
    client(&s).execute(&c).await.unwrap();
    // A comment needs no lock version, so the work package is not read.
    assert_eq!(count(&s, "GET").await, 0);
}

#[tokio::test]
async fn every_request_is_signed_with_the_key_as_the_password_of_apikey() {
    let s = instance().await;
    Mock::given(method("PATCH"))
        .respond_with(reply(200, "{}"))
        .mount(&s)
        .await;
    let c = OpenProjectCall::Version {
        id: 101,
        version: None,
    };
    client(&s).execute(&c).await.unwrap();
    for r in s.received_requests().await.unwrap() {
        let auth = r
            .headers
            .get("authorization")
            .map(|v| v.to_str().unwrap().to_string());
        assert_eq!(
            auth.as_deref(),
            Some("Basic YXBpa2V5OmR1bW15LWtleQ=="),
            "{}",
            r.url
        );
    }
}

#[tokio::test]
async fn openproject_writes_only_the_explicit_status_if_the_workflow_allows_it() {
    let s = instance().await;
    takes_patch(
        &s,
        json!({"lockVersion":4,"_links":{"status":{"href":"/api/v3/statuses/7"}}}),
    )
    .await;
    let configured = client(&s).with_status_overrides(
        serde_json::from_str(r#"{"demo-project":{"In progress":"Review", "Unavailable":"Done"}}"#)
            .unwrap(),
    );
    let call = |status| OpenProjectCall::Status {
        id: 101,
        project: Some("demo-project".into()),
        status,
    };
    configured
        .execute(&call(TicketStatus::Review))
        .await
        .unwrap();
    assert!(configured.execute(&call(TicketStatus::Done)).await.is_err());
    assert_eq!(
        count(&s, "PATCH").await,
        1,
        "no fallback write to the closed status"
    );
}

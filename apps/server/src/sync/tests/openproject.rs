//! OpenProject through the server: sync, health and the picker routes. wiremock only; the answers
//! are the replayed fixtures of the integrations tests.

use super::*;
use crate::config::OpenProjectConfig;
use cockpit_core::TicketProvider;
use cockpit_core::api::{IterationsResponse, TicketProjectsResponse};

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!(
            "../../../../../crates/integrations/tests/fixtures/",
            $name
        ))
    };
}

fn openproject_sources(url: &str) -> Sources {
    Sources {
        ticket_provider: TicketProvider::OpenProject,
        openproject: Some(OpenProjectConfig {
            url: url.into(),
            projects: vec!["demo-project".into()],
        }),
        interval: Duration::from_secs(120),
        ..Sources::default()
    }
}

pub(super) fn openproject_state(url: &str, with_key: bool) -> AppState {
    let secrets = Arc::new(MemoryStore::new());
    if with_key {
        secrets
            .set(secrets::OPENPROJECT, &Secret::new("dummy-key"))
            .unwrap();
    }
    AppState::with_sources(
        db::open_in_memory().unwrap(),
        secrets,
        8787,
        openproject_sources(url),
    )
}

pub(super) async fn instance() -> MockServer {
    let s = MockServer::start().await;
    for (p, text) in [
        ("/api/v3/users/me", fixture!("op_me.json")),
        ("/api/v3/statuses", fixture!("op_statuses.json")),
        ("/api/v3/projects", fixture!("op_projects.json")),
        ("/api/v3/versions", fixture!("op_versions.json")),
        (
            "/api/v3/projects/demo-project/versions",
            fixture!("op_versions.json"),
        ),
        (
            "/api/v3/projects/demo-project/work_packages",
            fixture!("op_work_packages_demo.json"),
        ),
        (
            "/api/v3/work_packages/101/activities",
            fixture!("op_activities_101.json"),
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(ResponseTemplate::new(200).set_body_raw(text, "application/hal+json"))
            .mount(&s)
            .await;
    }
    Mock::given(method("GET"))
        .and(path_regex(r"^/api/v3/work_packages/\d+/activities$"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"_type":"Collection","total":0,"count":0,"_embedded":{"elements":[]}}"#,
            "application/hal+json",
        ))
        .with_priority(200)
        .mount(&s)
        .await;
    s
}

#[tokio::test]
async fn the_sync_reads_work_packages_and_health_says_so() {
    let op = instance().await;
    let st = openproject_state(&op.uri(), true);
    let (status, _) = sync(&st).await;
    assert_eq!(status, StatusCode::OK);
    let (ws, _) = snapshot(&st).await;
    let item = ws.item_by_key("OP-101").expect("a work package is an item");
    assert_eq!(item.source, cockpit_core::Source::OpenProject);
    let h = health(&st).await;
    assert_eq!(h["sync"]["openproject"], "ok", "{h}");
    assert_eq!(h["tickets"]["provider"], "openproject", "{h}");
    assert_eq!(h["tickets"]["connected"], true, "{h}");
    assert_eq!(h["connections"]["openproject"], true, "{h}");
    // Only reads: no call that changes anything.
    assert!(
        op.received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.method.as_str() == "GET")
    );
}

#[tokio::test]
async fn without_a_key_nothing_is_asked_and_health_says_not_connected() {
    let op = instance().await;
    let st = openproject_state(&op.uri(), false);
    sync(&st).await;
    assert!(op.received_requests().await.unwrap().is_empty());
    let h = health(&st).await;
    assert_eq!(h["tickets"]["connected"], false, "{h}");
    assert_eq!(h["connections"]["openproject"], false, "{h}");
}

#[tokio::test]
async fn the_pickers_answer_for_openproject() {
    let op = instance().await;
    let st = openproject_state(&op.uri(), true);
    let get_json = |uri: &'static str| {
        let st = st.clone();
        async move {
            let (status, body) =
                send_request(&st, request("GET", uri).body(Body::empty()).unwrap()).await;
            assert_eq!(status, StatusCode::OK, "{body}");
            body
        }
    };
    let projects: TicketProjectsResponse =
        serde_json::from_str(&get_json("/api/tickets/projects").await).unwrap();
    assert!(projects.active);
    assert!(projects.projects.iter().any(|p| p.key == "demo-project"));
    let iterations: IterationsResponse =
        serde_json::from_str(&get_json("/api/tickets/iterations?project=demo-project").await)
            .unwrap();
    assert!(iterations.active);
    assert!(!iterations.iterations.is_empty());
}

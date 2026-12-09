use super::*;
use crate::config::OpenProjectConfig;

/// A server whose OpenProject address is `url`; the key is only in the .env file on request.
fn openproject_state(url: &str, with_key: bool) -> Router {
    let secrets = Arc::new(MemoryStore::new());
    if with_key {
        secrets.set("openproject", &Secret::new(TOKEN)).unwrap();
    }
    let sources = Sources {
        openproject: (!url.is_empty()).then(|| OpenProjectConfig {
            url: url.into(),
            projects: vec![],
        }),
        ..Sources::default()
    };
    let state = AppState::create(
        db::open_in_memory().unwrap(),
        secrets,
        8787,
        sources,
        Settings::default(),
    );
    router(state, PathBuf::from("/x"))
}

async fn openproject_check(app: &Router) -> serde_json::Value {
    let (status, body) = send_request(
        app,
        request("POST", "/api/openproject/check")
            .header("content-type", "application/json")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(!body.contains(TOKEN), "key in the response: {body}");
    crate::german::german_json(&body)
}

#[tokio::test]
async fn the_openproject_test_asks_only_who_the_key_belongs_to() {
    let op = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3/users/me"))
        .and(header_exists("authorization"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(r#"{"id":7,"name":"Mira Keller"}"#),
        )
        .mount(&op)
        .await;
    let a = openproject_check(&openproject_state(&op.uri(), true)).await;
    assert_eq!(a["ok"], true);
    assert_eq!(a["cause"], "ok");
    assert_eq!(a["name"], "Mira Keller");
    let requests = op.received_requests().await.unwrap();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].method.as_str(), "GET");
}

#[tokio::test]
async fn the_openproject_test_names_the_cause_in_plain_text() {
    for (answer, cause) in [
        (ResponseTemplate::new(401), "token"),
        (ResponseTemplate::new(403), "permission"),
        (ResponseTemplate::new(404), "address"),
        (
            ResponseTemplate::new(200).set_body_string("<html>Login</html>"),
            "address",
        ),
        (ResponseTemplate::new(500), "other"),
    ] {
        let op = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v3/users/me"))
            .respond_with(answer)
            .mount(&op)
            .await;
        let a = openproject_check(&openproject_state(&op.uri(), true)).await;
        assert_eq!(a["ok"], false);
        assert_eq!(a["cause"], cause, "{a}");
        assert!(!a["message"].as_str().unwrap().is_empty());
    }
}

#[tokio::test]
async fn the_openproject_test_without_details_or_connection_calls_nothing() {
    assert_eq!(
        openproject_check(&openproject_state("http://127.0.0.1:1", true)).await["cause"],
        "reachable"
    );
    for (url, key) in [("http://127.0.0.1:1", false), ("", true)] {
        let a = openproject_check(&openproject_state(url, key)).await;
        assert_eq!(a["cause"], "details", "{url} {key}");
        assert_eq!(a["ok"], false);
    }
}

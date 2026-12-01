//! The Kong AI Gateway: own key header, route path kept, a missing model list is no error.

use super::*;
use wiremock::matchers::query_param_is_missing;

/// A route answering `GET <route>/v1/models` for a request that carries `header_name: KEY`.
async fn route(route: &str, header_name: &str, response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path(format!("{route}/v1/models")))
        .and(header(header_name, KEY))
        .respond_with(response)
        .expect(1)
        .mount(&server)
        .await;
    server
}

fn kong(server: &MockServer, route: &str, header: &str) -> Target {
    Target::from(Some(&format!("{}{route}", server.uri())), None)
        .with_key_header(Some(header.to_string()))
}

fn key() -> Secret {
    Secret::new(KEY)
}

#[tokio::test]
async fn the_key_goes_in_the_named_header_and_the_route_path_stays() {
    let server = route(
        "/acme-route",
        "apikey",
        ResponseTemplate::new(200).set_body_json(models(&["claude-sonnet-5-5"])),
    )
    .await;
    let z = kong(&server, "/acme-route/", "apikey");
    let l = models_load(&z, Some(&key())).await;
    assert!(l.loaded && l.key_ok, "{l:?}");
    assert_eq!(l.models, vec!["claude-sonnet-5-5"]);
    let seen = server.received_requests().await.unwrap();
    assert!(seen[0].headers.get("authorization").is_none());
    assert_eq!(seen[0].url.path(), "/acme-route/v1/models");
}

#[tokio::test]
async fn another_header_name_is_used_as_given() {
    let server = route(
        "/r",
        "X-Team-Key",
        ResponseTemplate::new(200).set_body_json(models(&["m"])),
    )
    .await;
    let p = verify(&kong(&server, "/r", "X-Team-Key"), Some(&key()), Some("m")).await;
    assert!(p.reachable && p.key_ok && p.model_present, "{p:?}");
}

#[tokio::test]
async fn a_route_that_ends_in_v1_does_not_get_a_second_one() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/acme-route/v1/models"))
        .and(header("apikey", KEY))
        .and(query_param_is_missing("limit"))
        .respond_with(ResponseTemplate::new(200).set_body_json(models(&["m"])))
        .expect(1)
        .mount(&server)
        .await;
    let z = kong(&server, "/acme-route/v1", "apikey");
    assert!(models_load(&z, Some(&key())).await.loaded);
}

#[tokio::test]
async fn a_missing_list_is_not_a_failure() {
    for status in [404, 405] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/acme-route/v1/models"))
            .and(header("apikey", KEY))
            .respond_with(ResponseTemplate::new(status))
            .expect(2)
            .mount(&server)
            .await;
        let z = kong(&server, "/acme-route", "apikey");
        let l = models_load(&z, Some(&key())).await;
        assert!(l.reachable && l.key_ok && !l.loaded && l.models.is_empty());
        assert!(l.hint.unwrap().render(Lang::En).contains("no model list"));
        let p = verify(&z, Some(&key()), Some("claude-sonnet-5-5")).await;
        assert!(
            p.configured && p.reachable && p.key_ok && p.model_present,
            "{p:?}"
        );
    }
}

#[tokio::test]
async fn an_answer_that_is_not_a_list_counts_as_no_list() {
    let server = route(
        "/r",
        "apikey",
        ResponseTemplate::new(200).set_body_string("<html>"),
    )
    .await;
    let p = verify(&kong(&server, "/r", "apikey"), Some(&key()), Some("m")).await;
    assert!(p.reachable && p.key_ok);
}

#[tokio::test]
async fn without_a_model_the_check_asks_for_one() {
    let server = route("/r", "apikey", ResponseTemplate::new(404)).await;
    let p = verify(&kong(&server, "/r", "apikey"), Some(&key()), None).await;
    assert!(p.reachable && p.key_ok && !p.model_present);
    assert!(p.hint.unwrap().render(Lang::De).contains("Kein Modell"));
}

#[tokio::test]
async fn a_wrong_key_is_still_found_out() {
    for status in [401, 403] {
        let server = route("/r", "apikey", ResponseTemplate::new(status)).await;
        let p = verify(&kong(&server, "/r", "apikey"), Some(&key()), Some("m")).await;
        assert!(p.reachable && !p.key_ok && !p.model_present, "{p:?}");
    }
}

#[tokio::test]
async fn a_failing_gateway_is_still_an_error() {
    let server = route("/r", "apikey", ResponseTemplate::new(502)).await;
    let p = verify(&kong(&server, "/r", "apikey"), Some(&key()), Some("m")).await;
    assert!(p.reachable && !p.key_ok && !p.model_present);
    assert!(p.hint.unwrap().render(Lang::En).contains("502"));
}

#[tokio::test]
async fn an_unreachable_gateway_is_still_found_out() {
    let free = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let z = Target::from(Some(&format!("http://127.0.0.1:{free}/r")), None)
        .with_key_header(Some("apikey".into()));
    let p = verify(&z, Some(&key()), Some("m")).await;
    assert!(p.configured && !p.reachable && !p.key_ok);
}

#[tokio::test]
async fn other_endpoints_keep_the_bearer_key_and_fail_without_a_list() {
    let server = proxy(ResponseTemplate::new(404)).await;
    let p = verify(&target(&server), Some(&key()), Some("m")).await;
    assert!(p.reachable && !p.key_ok);
    let seen = server.received_requests().await.unwrap();
    assert!(seen[0].headers.get("apikey").is_none());
}

#[test]
fn a_direct_target_ignores_the_header() {
    let z = Target::from(None, None).with_key_header(Some("apikey".into()));
    assert_eq!(z.key_header, None);
}

#[tokio::test]
async fn the_key_never_shows_up_in_the_result() {
    let server = route("/r", "apikey", ResponseTemplate::new(404)).await;
    let p = verify(&kong(&server, "/r", "apikey"), Some(&key()), Some("m")).await;
    assert!(!format!("{p:?}").contains(KEY));
}

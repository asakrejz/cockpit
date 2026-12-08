//! Switching the ticket provider: the next sync takes the tickets of the other one out.

use cockpit_core::TicketProvider;

use super::projects::{project_sources, projects_server};
use super::*;

/// Jira with the one ticket `WEB-7`.
async fn jira_server() -> MockServer {
    let s = MockServer::start().await;
    get(&s, "/rest/api/3/myself", ok(json!({"accountId": "ich"}))).await;
    let issue = json!({"key": "WEB-7", "fields": {"summary": "Aus Jira",
        "status": {"name": "To Do", "statusCategory": {"key": "new"}},
        "updated": "2024-05-14T10:00:00Z"}});
    get(&s, "/rest/api/3/search/jql", ok(json!({"issues": [issue]}))).await;
    get(
        &s,
        "/rest/api/3/issue/WEB-7/comment",
        ok(json!({"comments": []})),
    )
    .await;
    s
}

/// Jira and a GitHub project are both set up; `chosen` delivers the tickets.
fn both_set_up(github: &MockServer, jira: &MockServer, chosen: TicketProvider) -> Sources {
    Sources {
        jira: Some(JiraConfig {
            site: jira.uri(),
            email: "ich@firma.example".into(),
            projects: vec!["WEB".into()],
            jql: None,
            hidden_fields: vec![],
            field_order: vec![],
            team_field: None,
        }),
        ..project_sources(&github.uri(), chosen)
    }
}

fn with_keys(sources: Sources, keys: &[&str]) -> AppState {
    let secrets = Arc::new(MemoryStore::new());
    for key in keys {
        secrets.set(key, &Secret::new(TOKEN)).unwrap();
    }
    AppState::with_sources(db::open_in_memory().unwrap(), secrets, 8787, sources)
}

/// The same as saving another choice in the setup, with the test addresses kept.
fn switch(st: &AppState, sources: Sources) {
    *st.inner.sources.write().unwrap() = Arc::new(sources);
}

async fn requests(s: &MockServer) -> usize {
    s.received_requests().await.unwrap().len()
}

#[tokio::test]
async fn after_a_switch_only_the_chosen_provider_has_tickets() {
    let (g, j) = (projects_server().await, jira_server().await);
    let st = with_keys(
        both_set_up(&g, &j, TicketProvider::Jira),
        &[secrets::GITHUB, secrets::JIRA],
    );
    sync(&st).await;
    let (ws, _) = snapshot(&st).await;
    assert!(ws.item_by_key("WEB-7").is_some());
    assert!(ws.item_by_key("acme/app#12").is_none());
    let jira_item = ws.item_by_key("WEB-7").unwrap().id.clone();
    let (status, body) = action(&st, json!({"Snooze": {"item": jira_item}})).await;
    assert_eq!(status, StatusCode::OK, "{body}");

    switch(&st, both_set_up(&g, &j, TicketProvider::GitHubProjects));
    let asked = requests(&j).await;
    sync(&st).await;
    let (ws, _) = snapshot(&st).await;
    assert!(ws.item_by_key("WEB-7").is_none());
    assert!(ws.snoozed.is_empty());
    assert!(ws.item_by_key("acme/app#12").is_some());
    assert_eq!(requests(&j).await, asked, "Jira is not asked any more");
    let h = health(&st).await;
    assert_eq!(h["sync"]["jira"], "off", "{h}");
    assert_eq!(h["sync"]["github_projects"], "ok", "{h}");
    assert!(
        !h["sync"]["details"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["source"] == "jira"),
        "{h}"
    );

    switch(&st, both_set_up(&g, &j, TicketProvider::Jira));
    sync(&st).await;
    let (ws, _) = snapshot(&st).await;
    assert!(ws.item_by_key("WEB-7").is_some());
    assert!(ws.item_by_key("acme/app#12").is_none());
    assert!(ws.sync.projects.is_empty());
}

#[tokio::test]
async fn the_old_tickets_go_even_if_the_new_provider_is_not_connected_yet() {
    let (g, j) = (projects_server().await, jira_server().await);
    let st = with_keys(both_set_up(&g, &j, TicketProvider::Jira), &[secrets::JIRA]);
    sync(&st).await;
    assert!(snapshot(&st).await.0.item_by_key("WEB-7").is_some());

    switch(&st, both_set_up(&g, &j, TicketProvider::GitHubProjects));
    let (status, answer) = sync(&st).await;
    assert_eq!((status, &answer["active"]), (StatusCode::OK, &json!(false)));
    let (ws, revision) = snapshot(&st).await;
    assert!(ws.item_by_key("WEB-7").is_none());
    assert_eq!(requests(&g).await, 0);

    // Once they are gone a sync has nothing to do.
    sync(&st).await;
    assert_eq!(snapshot(&st).await.1, revision);
}

#[tokio::test]
async fn a_sync_of_one_source_also_drops_the_other_providers_tickets() {
    let (g, j) = (projects_server().await, jira_server().await);
    let st = with_keys(
        both_set_up(&g, &j, TicketProvider::Jira),
        &[secrets::GITHUB, secrets::JIRA],
    );
    sync(&st).await;
    switch(&st, both_set_up(&g, &j, TicketProvider::GitHubProjects));
    // What a webhook or the regular tick asks for.
    st.sync_sources(&[Source::GitHub]).await.unwrap();
    assert!(snapshot(&st).await.0.item_by_key("WEB-7").is_none());
}

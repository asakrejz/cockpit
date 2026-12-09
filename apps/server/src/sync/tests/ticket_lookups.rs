//! The lookups behind the dialogs for a new ticket (`/api/tickets/…`) are answered by the active
//! provider only, and each provider answers in its own way.

use super::projects::{project_sources, projects_server};
use super::*;
use cockpit_core::TicketProvider;
use cockpit_core::api::{
    AssignableResponse, IssueTypesResponse, IterationsResponse, RequiredFieldsResponse,
};

async fn fetch<T: serde::de::DeserializeOwned>(state: &AppState, uri: &str) -> T {
    let req = request("GET", uri).body(Body::empty()).unwrap();
    let (status, body) = send_request(state, req).await;
    assert_eq!(status, StatusCode::OK, "{uri}: {body}");
    serde_json::from_str(&body).unwrap()
}

/// GitHub Projects is chosen while Jira is configured too.
fn both_configured(github: &str, jira: &str) -> AppState {
    let secrets = Arc::new(MemoryStore::new());
    secrets.set(secrets::GITHUB, &Secret::new(TOKEN)).unwrap();
    secrets
        .set(secrets::JIRA, &Secret::new("jira-geheim"))
        .unwrap();
    let sources = Sources {
        jira: Some(JiraConfig {
            site: jira.into(),
            email: "ich@firma.example".into(),
            projects: vec!["WEB".into()],
            jql: None,
            hidden_fields: vec![],
            field_order: vec![],
            team_field: None,
        }),
        ..project_sources(github, TicketProvider::GitHubProjects)
    };
    AppState::with_sources(db::open_in_memory().unwrap(), secrets, 8787, sources)
}

#[tokio::test]
async fn github_projects_answers_from_the_synced_projects_and_never_asks_jira() {
    let g = projects_server().await;
    let j = MockServer::start().await;
    let st = both_configured(&g.uri(), &j.uri());
    sync(&st).await;

    let projects: TicketProjectsResponse = fetch(&st, "/api/tickets/projects").await;
    assert!(projects.active);
    assert_eq!(
        projects.projects,
        [TicketProject {
            key: "PVT_acme3".into(),
            name: "App roadmap".into()
        }]
    );
    // A provider without issue types, required fields or sprints answers with empty lists.
    let types: IssueTypesResponse = fetch(&st, "/api/tickets/issue-types?project=PVT_acme3").await;
    assert!(types.active && types.types.is_empty());
    let fields: RequiredFieldsResponse = fetch(
        &st,
        "/api/tickets/create-fields?project=PVT_acme3&issue_type=1",
    )
    .await;
    assert!(fields.active && fields.fields.is_empty());
    let iterations: IterationsResponse =
        fetch(&st, "/api/tickets/iterations?project=PVT_acme3").await;
    assert!(iterations.active && iterations.iterations.is_empty() && iterations.complete);
    assert!(
        j.received_requests().await.unwrap().is_empty(),
        "Jira is not the active provider"
    );
}

#[tokio::test]
async fn github_projects_lists_the_assignees_of_the_repository_with_you_first_named() {
    let g = projects_server().await;
    get(
        &g,
        "/repos/acme/app/assignees",
        ok(json!([{"login": "mkeller"}, {"login": "lena"}])),
    )
    .await;
    let st = state(
        project_sources(&g.uri(), TicketProvider::GitHubProjects),
        true,
    );
    let answer: AssignableResponse =
        fetch(&st, "/api/tickets/assignable?repo=acme/app&query=").await;
    assert!(answer.active);
    assert_eq!(answer.people[0], cockpit_core::Person::me());
    assert_eq!(answer.people[1].name, "lena");
}

#[tokio::test]
async fn without_an_active_provider_every_lookup_is_inactive() {
    let st = state(Sources::default(), false);
    let projects: TicketProjectsResponse = fetch(&st, "/api/tickets/projects").await;
    assert_eq!(projects, TicketProjectsResponse::default());
    let people: AssignableResponse = fetch(&st, "/api/tickets/assignable?project=WEB").await;
    assert_eq!(people, AssignableResponse::default());
}

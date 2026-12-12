//! A new Jira ticket: the issue types for the dialog (`GET /api/tickets/issue-types`) and creating
//! the ticket, which goes to Jira first and is booked locally with Jira's key afterwards.

use super::*;
use cockpit_core::api::{ActionResponse, IssueTypesResponse};
use cockpit_core::{Person, Priority};

async fn issue_types(state: &AppState, project: &str) -> (StatusCode, String) {
    let req = request(
        "GET",
        &format!("/api/tickets/issue-types?project={project}"),
    )
    .body(Body::empty())
    .unwrap();
    send_request(state, req).await
}

fn create(summary: &str) -> serde_json::Value {
    json!({"CreateTicket": {
        "project": "WEB",
        "issue_type": "Bug",
        "title": summary,
        "description": "Steps",
        // What the browser sends here is never booked.
        "created": {"id": "web-1", "key": "WEB-1", "url": ""}
    }})
}

#[tokio::test]
async fn the_dialog_gets_the_issue_types_of_the_project() {
    let j = MockServer::start().await;
    get(
        &j,
        "/rest/api/3/project/WEB",
        ok(json!({"key": "WEB", "issueTypes": [
            {"id": "1", "name": "Task", "subtask": false},
            {"id": "2", "name": "Sub-task", "subtask": true}
        ]})),
    )
    .await;
    let state = jira_state(&j.uri());
    let (status, body) = issue_types(&state, "WEB").await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let answer: IssueTypesResponse = serde_json::from_str(&body).unwrap();
    assert!(answer.active);
    let names: Vec<&str> = answer.types.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, ["Task"]);
}

#[tokio::test]
async fn the_issue_types_need_jira_and_a_project_key() {
    let state = state(Sources::default(), false);
    let (status, body) = issue_types(&state, "WEB").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        serde_json::from_str::<IssueTypesResponse>(&body).unwrap(),
        IssueTypesResponse::default()
    );
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    let (status, _) = issue_types(&state, "WEB%26x%3D1").await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(j.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_new_ticket_is_created_in_jira_and_booked_with_jiras_key() {
    let j = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .and(wiremock::matchers::body_partial_json(json!({"fields": {
            "project": {"key": "WEB"},
            "issuetype": {"name": "Bug"},
            "summary": "Login fails"
        }})))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({"id": "10500", "key": "WEB-42"})),
        )
        .expect(1)
        .mount(&j)
        .await;
    let state = jira_state(&j.uri());
    let (status, body) = action(&state, create("Login fails")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (ws, _) = snapshot(&state).await;
    let item = ws.item_by_key("WEB-42").expect("booked with Jira's key");
    assert_eq!(item.id, "web-42");
    assert_eq!(item.title, "Login fails");
    assert!(ws.sync.is_synced("web-42"));
    assert!(
        ws.item_by_key("WEB-1").is_none(),
        "the browser's answer is dropped"
    );
}

#[tokio::test]
async fn an_old_client_still_creates_a_ticket_with_the_old_names() {
    let j = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .and(wiremock::matchers::body_partial_json(json!({"fields": {
            "summary": "Login fails"
        }})))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({"id": "10500", "key": "WEB-42"})),
        )
        .expect(1)
        .mount(&j)
        .await;
    let state = jira_state(&j.uri());
    let old = json!({"CreateJiraTicket": {
        "project": "WEB", "issue_type": "Bug", "summary": "Login fails"
    }});
    let (status, body) = action(&state, old).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(snapshot(&state).await.0.item_by_key("WEB-42").is_some());
}

#[tokio::test]
async fn a_ticket_for_the_other_provider_is_refused_before_anything_is_sent() {
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    let issue = json!({"CreateTicket": {
        "provider": "github_projects", "project": "PVT_1", "repo": "acme/app", "title": "x"
    }});
    let (status, body) = action(&state, issue).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(j.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn what_jira_does_not_take_never_reaches_it() {
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    let mut a = create("Login fails");
    a["CreateTicket"]["repo"] = json!("acme/app");
    let (status, body) = action(&state, a).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(j.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn an_empty_summary_never_reaches_jira() {
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    let (status, _) = action(&state, create("   ")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(j.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_refused_ticket_books_nothing_and_says_why() {
    let j = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"errorMessages": [], "errors": {"priority": "Priority is required."}}),
        ))
        .expect(1)
        .mount(&j)
        .await;
    let state = jira_state(&j.uri());
    let before = snapshot(&state).await.0.items.len();
    let (status, body) = action(&state, create("Login fails")).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert!(body.contains("Priority is required"), "{body}");
    assert_eq!(snapshot(&state).await.0.items.len(), before);
}

/// A Jira site that creates WEB-42 and knows what the three choices need: the sprint field, the
/// people of the project and the priorities of the ticket.
async fn site_for_choices() -> MockServer {
    let j = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({"id": "10500", "key": "WEB-42"})),
        )
        .expect(1)
        .mount(&j)
        .await;
    get(
        &j,
        "/rest/api/3/field",
        ok(json!([
            {"id": "customfield_10020", "name": "Sprint",
             "schema": {"type": "array", "custom": "com.pyxis.greenhopper.jira:gh-sprint"}}
        ])),
    )
    .await;
    get(
        &j,
        "/rest/api/3/user/assignable/search",
        ok(json!([{"accountId": "dummy-acc-1", "displayName": "Ada Lovelace"}])),
    )
    .await;
    get(
        &j,
        "/rest/api/3/issue/WEB-42/editmeta",
        ok(json!({"fields": {"priority": {"allowedValues": [
            {"id": "2", "name": "High"}, {"id": "3", "name": "Medium"}
        ]}}})),
    )
    .await;
    j
}

/// Expects exactly one `PUT` with this body and answers it with `status`.
async fn put(j: &MockServer, at: &str, body: serde_json::Value, status: u16) {
    Mock::given(method("PUT"))
        .and(path(at))
        .and(wiremock::matchers::body_json(body))
        .respond_with(
            ResponseTemplate::new(status).set_body_json(
                json!({"errorMessages": ["Sprint is not on this board"], "errors": {}}),
            ),
        )
        .expect(1)
        .mount(j)
        .await;
}

fn create_with(
    sprint: serde_json::Value,
    assignee: serde_json::Value,
    priority: serde_json::Value,
) -> serde_json::Value {
    let mut action = create("Login fails");
    let fields = &mut action["CreateTicket"];
    fields["iteration"] = sprint;
    fields["assignee"] = assignee;
    fields["priority"] = priority;
    action
}

fn planned_sprint() -> serde_json::Value {
    json!({"id": "31", "name": "Refinement", "state": "future"})
}

fn ada() -> serde_json::Value {
    json!(Person::new("Ada Lovelace", "AL"))
}

/// What reached Jira with `PUT` or `POST`, in order.
async fn writes(j: &MockServer) -> Vec<String> {
    j.received_requests()
        .await
        .unwrap()
        .iter()
        .filter(|r| r.method.as_str() != "GET")
        .map(|r| format!("{} {}", r.method, r.url.path()))
        .collect()
}

#[tokio::test]
async fn the_choices_follow_the_new_ticket_one_after_another() {
    let j = site_for_choices().await;
    put(
        &j,
        "/rest/api/3/issue/WEB-42",
        json!({"fields": {"customfield_10020": 31}}),
        204,
    )
    .await;
    put(
        &j,
        "/rest/api/3/issue/WEB-42/assignee",
        json!({"accountId": "dummy-acc-1"}),
        204,
    )
    .await;
    put(
        &j,
        "/rest/api/3/issue/WEB-42",
        json!({"fields": {"priority": {"id": "2"}}}),
        204,
    )
    .await;
    let state = jira_state(&j.uri());
    let (status, body) = action(&state, create_with(planned_sprint(), ada(), json!("High"))).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        writes(&j).await,
        [
            "POST /rest/api/3/issue",
            "PUT /rest/api/3/issue/WEB-42",
            "PUT /rest/api/3/issue/WEB-42/assignee",
            "PUT /rest/api/3/issue/WEB-42",
        ]
    );
    let (ws, revision) = snapshot(&state).await;
    let ticket = ws.item_by_key("WEB-42").unwrap();
    assert_eq!(ticket.open_sprint().unwrap().id, "31");
    assert_eq!(ticket.owner.name, "Ada Lovelace");
    assert_eq!(ticket.priority, Priority::High);
    let answer: ActionResponse = serde_json::from_str(&body).unwrap();
    assert_eq!(answer.revision, revision);
}

#[tokio::test]
async fn a_refused_step_keeps_the_ticket_runs_the_others_and_is_named() {
    let j = site_for_choices().await;
    put(
        &j,
        "/rest/api/3/issue/WEB-42",
        json!({"fields": {"customfield_10020": 31}}),
        400,
    )
    .await;
    put(
        &j,
        "/rest/api/3/issue/WEB-42/assignee",
        json!({"accountId": "dummy-acc-1"}),
        204,
    )
    .await;
    put(
        &j,
        "/rest/api/3/issue/WEB-42",
        json!({"fields": {"priority": {"id": "2"}}}),
        204,
    )
    .await;
    let state = jira_state(&j.uri());
    let (status, body) = action(&state, create_with(planned_sprint(), ada(), json!("High"))).await;
    assert_eq!(status, StatusCode::OK);
    let answer: cockpit_core::api::ActionResponse = serde_json::from_str(&body).unwrap();
    let warning =
        serde_json::to_string(&answer.warning.expect("a partial success warning")).unwrap();
    for part in [
        "inbox_new_ticket.incomplete",
        "WEB-42",
        "inbox_new_ticket.sprint_failed",
        "Sprint is not on this board",
    ] {
        assert!(warning.contains(part), "{part}: {body}");
    }
    assert!(!warning.contains("assignee_failed"), "{body}");
    assert!(!warning.contains("priority_failed"), "{body}");
    let (ws, revision) = snapshot(&state).await;
    assert_eq!(answer.revision, revision);
    let ticket = ws.item_by_key("WEB-42").expect("the ticket stays");
    assert!(ticket.open_sprint().is_none());
    assert_eq!(ticket.owner.name, "Ada Lovelace");
    assert_eq!(ticket.priority, Priority::High);
}

#[tokio::test]
async fn a_choice_that_equals_the_placeholder_still_reaches_jira() {
    let j = site_for_choices().await;
    put(
        &j,
        "/rest/api/3/issue/WEB-42/assignee",
        json!({"accountId": null}),
        204,
    )
    .await;
    put(
        &j,
        "/rest/api/3/issue/WEB-42",
        json!({"fields": {"priority": {"id": "3"}}}),
        204,
    )
    .await;
    let state = jira_state(&j.uri());
    let (status, body) = action(
        &state,
        create_with(json!(null), json!(Person::nobody()), json!("Medium")),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn without_choices_nothing_follows_the_new_ticket() {
    let j = site_for_choices().await;
    let state = jira_state(&j.uri());
    let (status, body) = action(&state, create("Login fails")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(j.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_closed_sprint_or_one_without_id_never_reaches_jira() {
    let j = MockServer::start().await;
    let state = jira_state(&j.uri());
    for sprint in [
        json!({"id": "26", "name": "Last", "state": "closed"}),
        json!({"name": "No ID", "state": "future"}),
    ] {
        let (status, _) = action(&state, create_with(sprint, json!(null), json!(null))).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }
    assert!(j.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn creating_from_a_pull_request_books_the_link_and_rejects_a_second_post() {
    use cockpit_core::{Action, Actor, Loaded, Outcome, PrKey, Remote, Source, SourceData};
    let j = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .respond_with(
            ResponseTemplate::new(201).set_body_json(json!({"id":"10500","key":"WEB-42"})),
        )
        .expect(1)
        .mount(&j)
        .await;
    let state = jira_state(&j.uri());
    let pr = PrKey::new("acme/app", 71);
    let mut review = cockpit_core::demo::workspace().reviews.remove(0);
    review.repo = pr.repo.clone();
    review.number = pr.number;
    review.ticket_key = None;
    review.branch = "fix/export".into();
    review.title = "Repair export".into();
    review.description.clear();
    state
        .local_apply(
            Action::SyncRemote {
                remote: Remote {
                    sources: vec![SourceData {
                        source: Source::GitHub,
                        outcome: Outcome::Loaded(Loaded {
                            reviews: vec![review],
                            ..Default::default()
                        }),
                    }],
                },
            },
            Actor::System,
        )
        .await
        .expect("seed a review without calling GitHub");
    let mut request = create("Repair export");
    request["CreateTicket"]["from_pr"] = serde_json::to_value(&pr).unwrap();
    let (status, body) = action(&state, request.clone()).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (ws, _) = snapshot(&state).await;
    assert_eq!(ws.ticket_of_pr(&pr).unwrap().key, "WEB-42");
    let (status, body) = action(&state, request).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert!(body.contains("core_action.err_pr_has_ticket"), "{body}");
    assert_eq!(j.received_requests().await.unwrap().len(), 1);
}

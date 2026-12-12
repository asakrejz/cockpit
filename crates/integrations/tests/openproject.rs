//! OpenProject as a source of tickets against replayed answers (`tests/fixtures/op_*.json`,
//! written from the public API documentation, never recorded from a real instance).

use cockpit_core::{
    Action, Outcome, Problem, Remote, Scope, Source, SprintState, TicketStatus, Workspace, sync,
};
use cockpit_integrations::openproject::OpenProjectClient;
use cockpit_integrations::outbound::{OpenProjectAssignee, OpenProjectCall, Outbound, TicketCall};
use cockpit_integrations::tickets::TicketProvider;
use cockpit_integrations::{Error, OpenProjectService, Secret, Services, TicketService};
use serde_json::json;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!("fixtures/", $name))
    };
}

/// 2024-05-14T12:00:00Z in milliseconds.
const NOW_MS: u64 = 1_715_688_000_000;
/// `apikey:dummy-key`, base64.
const BASIC: &str = "Basic YXBpa2V5OmR1bW15LWtleQ==";

fn ok(text: &str) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(text.to_string(), "application/hal+json")
}

async fn get(s: &MockServer, p: &str, text: &str) {
    Mock::given(method("GET"))
        .and(path(p))
        .respond_with(ok(text))
        .mount(s)
        .await;
}

fn client(s: &MockServer) -> OpenProjectClient {
    OpenProjectClient::new(&s.uri(), Secret::new("dummy-key")).unwrap()
}

fn service(s: &MockServer, projects: &[&str]) -> OpenProjectService {
    OpenProjectService {
        client: client(s),
        projects: projects.iter().map(|p| p.to_string()).collect(),
    }
}

/// An instance with the lookups and the work packages of `demo-project`.
async fn instance() -> MockServer {
    let s = MockServer::start().await;
    get(&s, "/api/v3/users/me", fixture!("op_me.json")).await;
    get(&s, "/api/v3/statuses", fixture!("op_statuses.json")).await;
    get(&s, "/api/v3/projects", fixture!("op_projects.json")).await;
    get(&s, "/api/v3/versions", fixture!("op_versions.json")).await;
    get(
        &s,
        "/api/v3/projects/demo-project/work_packages",
        fixture!("op_work_packages_demo.json"),
    )
    .await;
    get(
        &s,
        "/api/v3/work_packages/101/activities",
        fixture!("op_activities_101.json"),
    )
    .await;
    get(
        &s,
        "/api/v3/work_packages/102/activities",
        r#"{"_type":"Collection","total":0,"count":0,"_embedded":{"elements":[]}}"#,
    )
    .await;
    s
}

fn services(s: &MockServer, projects: &[&str]) -> Services {
    Services {
        tickets: Some(TicketService::OpenProject(service(s, projects))),
        ..Default::default()
    }
}

async fn fetch(svc: &Services, known: &Workspace) -> cockpit_core::Loaded {
    let remote: Remote = svc.fetch(known, NOW_MS, &[]).await;
    let [data] = remote.sources.try_into().expect("one source");
    assert_eq!(data.source, Source::OpenProject);
    match data.outcome {
        Outcome::Loaded(l) => l,
        other => panic!("not loaded: {other:?}"),
    }
}

#[tokio::test]
async fn the_sync_loads_the_open_work_packages_of_the_configured_projects() {
    let s = instance().await;
    let loaded = fetch(&services(&s, &["demo-project"]), &Workspace::default()).await;
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let [a, b] = loaded.items.as_slice() else {
        panic!("two work packages: {:?}", loaded.items)
    };
    assert_eq!((a.key.as_str(), a.scope), ("OP-101", Scope::Mine));
    assert_eq!(a.status, TicketStatus::InProgress);
    assert_eq!(a.comments.len(), 2, "the comments come with it");
    assert_eq!(
        a.sprint.as_ref().map(|v| (v.name.as_str(), v.state)),
        Some(("Release 1.0", SprintState::Active))
    );
    assert_eq!((b.key.as_str(), b.scope), ("OP-102", Scope::Team));
    assert!(b.comments.is_empty());

    // Only reads, signed with the key as the password of the user `apikey`.
    let requests = s.received_requests().await.unwrap();
    assert!(
        requests
            .iter()
            .all(|r| r.method == wiremock::http::Method::GET)
    );
    assert!(
        requests.iter().all(|r| {
            r.headers.get("authorization").map(|v| v.to_str().unwrap()) == Some(BASIC)
        })
    );
}

#[tokio::test]
async fn the_request_asks_for_open_work_packages_newest_change_first() {
    let s = instance().await;
    fetch(&services(&s, &["demo-project"]), &Workspace::default()).await;
    let requests = s.received_requests().await.unwrap();
    let list = requests
        .iter()
        .find(|r| r.url.path() == "/api/v3/projects/demo-project/work_packages")
        .expect("the project's list is asked for");
    let query = |name: &str| {
        list.url
            .query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.to_string())
    };
    assert_eq!(
        query("filters").as_deref(),
        Some(r#"[{"status":{"operator":"o","values":null}}]"#)
    );
    assert_eq!(
        query("sortBy").as_deref(),
        Some(r#"[["updatedAt","desc"]]"#)
    );
    assert_eq!(query("pageSize").as_deref(), Some("100"));
    assert_eq!(query("offset").as_deref(), Some("1"));
}

#[tokio::test]
async fn without_projects_every_visible_work_package_loads_and_doubles_count_once() {
    let s = instance().await;
    // The collection of all work packages repeats OP-101 in a second project's list.
    get(
        &s,
        "/api/v3/work_packages",
        fixture!("op_work_packages_demo.json"),
    )
    .await;
    let loaded = fetch(&services(&s, &[]), &Workspace::default()).await;
    assert_eq!(loaded.items.len(), 2);

    let s = instance().await;
    get(
        &s,
        "/api/v3/projects/other-project/work_packages",
        fixture!("op_work_packages_other.json"),
    )
    .await;
    let loaded = fetch(
        &services(&s, &["demo-project", "other-project"]),
        &Workspace::default(),
    )
    .await;
    let keys: Vec<&str> = loaded.items.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys, ["OP-101", "OP-102"], "OP-101 comes from both lists");
}

#[tokio::test]
async fn a_list_continues_on_the_next_page_until_the_total_is_read() {
    let s = instance().await;
    let page = |offset: u32, id: u32, total: u32| {
        json!({
            "_type": "Collection", "total": total, "count": 1, "pageSize": 1, "offset": offset,
            "_embedded": {"elements": [{
                "_type": "WorkPackage", "id": id, "subject": format!("WP {id}"),
                "updatedAt": "2024-05-14T09:30:00.000Z",
                "_links": {"project": {"href": "/api/v3/projects/3", "title": "Demo project"}}
            }]}
        })
        .to_string()
    };
    let wiremock_page = |n: u32, body: String| {
        Mock::given(method("GET"))
            .and(path("/api/v3/projects/paged/work_packages"))
            .and(query_param("offset", n.to_string()))
            .respond_with(ok(&body))
    };
    wiremock_page(1, page(1, 201, 2)).mount(&s).await;
    wiremock_page(2, page(2, 202, 2)).mount(&s).await;
    for id in [201, 202] {
        get(
            &s,
            &format!("/api/v3/work_packages/{id}/activities"),
            r#"{"_type":"Collection","total":0,"count":0}"#,
        )
        .await;
    }
    let loaded = fetch(&services(&s, &["paged"]), &Workspace::default()).await;
    let keys: Vec<&str> = loaded.items.iter().map(|i| i.key.as_str()).collect();
    assert_eq!(keys.len(), 2, "{keys:?}");
}

#[tokio::test]
async fn at_most_the_limit_loads_and_a_hint_says_so() {
    let s = instance().await;
    let elements: Vec<_> = (1..=100u32)
        .map(|id| {
            json!({
                "_type": "WorkPackage", "id": id, "subject": "x",
                "updatedAt": format!("2024-05-14T09:{:02}:00.000Z", id % 60),
                "_links": {}
            })
        })
        .collect();
    let page = |n: u32| {
        json!({"_type": "Collection", "total": 450, "count": 100, "pageSize": 100, "offset": n,
               "_embedded": {"elements": elements}})
        .to_string()
    };
    for n in 1..=3 {
        Mock::given(method("GET"))
            .and(path("/api/v3/projects/big/work_packages"))
            .and(query_param("offset", n.to_string()))
            .respond_with(ok(&page(n)))
            .mount(&s)
            .await;
    }
    Mock::given(method("GET"))
        .and(wiremock::matchers::path_regex(
            r"^/api/v3/work_packages/\d+/activities$",
        ))
        .respond_with(ok(r#"{"_type":"Collection","total":0,"count":0}"#))
        .mount(&s)
        .await;
    let loaded = fetch(&services(&s, &["big"]), &Workspace::default()).await;
    // The same 100 IDs come back on every page, so the list has 100 different ones.
    assert_eq!(loaded.items.len(), 100);
    assert!(loaded.warnings.iter().any(|w| {
        w.render(cockpit_i18n::Lang::En)
            .contains("most recently changed")
    }));
}

#[tokio::test]
async fn a_project_that_cannot_be_read_is_a_hint_and_the_others_still_load() {
    let s = instance().await;
    Mock::given(method("GET"))
        .and(path("/api/v3/projects/secret/work_packages"))
        .respond_with(ResponseTemplate::new(404).set_body_raw(
            r#"{"_type":"Error","message":"The requested resource could not be found."}"#,
            "application/json",
        ))
        .mount(&s)
        .await;
    let loaded = fetch(
        &services(&s, &["secret", "demo-project"]),
        &Workspace::default(),
    )
    .await;
    assert_eq!(loaded.items.len(), 2);
    assert_eq!(loaded.warnings.len(), 1);
    assert!(
        loaded.warnings[0]
            .render(cockpit_i18n::Lang::En)
            .starts_with("secret: not found")
    );
}

#[tokio::test]
async fn the_comments_of_a_work_package_that_did_not_change_are_not_asked_for_again() {
    let s = instance().await;
    let svc = services(&s, &["demo-project"]);
    let first = fetch(&svc, &Workspace::default()).await;
    async fn asked(s: &MockServer) -> usize {
        s.received_requests()
            .await
            .unwrap()
            .iter()
            .filter(|r| r.url.path().ends_with("/activities"))
            .count()
    }
    assert_eq!(asked(&s).await, 2);

    let mut known = Workspace {
        items: first.items,
        ..Workspace::default()
    };
    let again = fetch(&svc, &known).await;
    assert_eq!(asked(&s).await, 2, "same change time: nothing asked");
    assert_eq!(again.items[0].comments.len(), 2);

    // A change since: the history is read again.
    known.items[0].updated_ms = Some(1);
    fetch(&svc, &known).await;
    assert_eq!(asked(&s).await, 3);
}

#[tokio::test]
async fn a_rejected_key_fails_the_source_and_an_unreadable_list_only_leaves_a_hint() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3/users/me"))
        .respond_with(ResponseTemplate::new(401).set_body_raw(
            fixture!("op_error_unauthenticated.json"),
            "application/json",
        ))
        .mount(&s)
        .await;
    let remote = services(&s, &[])
        .fetch(&Workspace::default(), NOW_MS, &[])
        .await;
    assert!(matches!(
        remote.sources[0].outcome,
        Outcome::Failed(Problem::Unauthorized)
    ));

    // Statuses and versions are optional: without them the tickets show less.
    let s = instance().await;
    for p in ["/api/v3/statuses", "/api/v3/versions"] {
        Mock::given(method("GET"))
            .and(path(p))
            .respond_with(ResponseTemplate::new(403))
            .with_priority(1)
            .mount(&s)
            .await;
    }
    let loaded = fetch(&services(&s, &["demo-project"]), &Workspace::default()).await;
    assert_eq!(loaded.items.len(), 2);
    assert_eq!(loaded.warnings.len(), 2);
    assert!(loaded.items[0].sprint.is_none());
    assert_eq!(
        loaded.items[0].status,
        TicketStatus::InProgress,
        "the title of the link still names the status"
    );
}

#[tokio::test]
async fn the_key_is_never_part_of_an_error() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3/users/me"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"_type":"Error","message":"bad dummy-key here"}"#,
            "application/json",
        ))
        .mount(&s)
        .await;
    let e = client(&s).my_name().await.unwrap_err();
    assert!(matches!(e, Error::Rejected(_)));
    assert!(!e.to_string().contains("dummy-key"), "{e}");
    assert!(!format!("{:?}", client(&s)).contains("dummy-key"));
}

#[tokio::test]
async fn the_connection_test_reads_the_name_of_the_key_holder() {
    let s = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v3/users/me"))
        .and(header("authorization", BASIC))
        .respond_with(ok(fixture!("op_me.json")))
        .mount(&s)
        .await;
    assert_eq!(client(&s).my_name().await.unwrap(), "Ada Lovelace");
}

#[tokio::test]
async fn the_pickers_list_the_configured_projects_and_the_versions_of_one() {
    let s = instance().await;
    get(
        &s,
        "/api/v3/projects/demo-project/versions",
        fixture!("op_versions.json"),
    )
    .await;
    let all = service(&s, &[])
        .projects(&Workspace::default())
        .await
        .unwrap();
    let keys: Vec<&str> = all.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["demo-project", "other-project"]);
    let one = service(&s, &["other-project"])
        .projects(&Workspace::default())
        .await
        .unwrap();
    assert_eq!(one.len(), 1);
    assert_eq!(one[0].name, "Other project");

    let found = service(&s, &[])
        .iterations("demo-project", &Workspace::default())
        .await
        .unwrap();
    assert!(found.complete);
    let names: Vec<&str> = found.sprints.iter().map(|v| v.name.as_str()).collect();
    assert_eq!(
        names,
        ["Release 1.0", "Release 2.0"],
        "open ones, begun first"
    );

    // A version list that cannot be read leaves the versions of the synced tickets.
    let found = service(&s, &[])
        .iterations("unknown", &Workspace::default())
        .await
        .unwrap();
    assert!(!found.complete && found.sprints.is_empty());
    let bad = service(&s, &[])
        .iterations("../etc", &Workspace::default())
        .await;
    assert!(matches!(bad, Err(Error::Coded(_))));
}

#[tokio::test]
async fn the_actions_on_a_work_package_become_the_calls_of_the_module_and_are_sent() {
    let s = instance().await;
    let svc = services(&s, &["demo-project"]);
    let loaded = fetch(&svc, &Workspace::default()).await;
    let items = loaded.items.clone();
    let remote = Remote {
        sources: vec![cockpit_core::SourceData {
            source: Source::OpenProject,
            outcome: Outcome::Loaded(loaded),
        }],
    };
    let ws = Workspace {
        items,
        sync: sync::merge(&Workspace::default(), &remote, NOW_MS).0.sync,
        ..Workspace::default()
    };
    let targets = svc.targets(None);
    let plan = |action: Action| {
        cockpit_integrations::outbound::plan_call(&ws, &ws, &action, &targets)
            .expect("planned")
            .map(|o| match o {
                Outbound::Ticket(TicketCall::OpenProject(call)) => call,
                other => panic!("not an OpenProject call: {other:?}"),
            })
    };
    let item = || "op-101".to_string();
    assert_eq!(
        plan(Action::SetStatus {
            item: item(),
            status: TicketStatus::Done
        }),
        Some(OpenProjectCall::Status {
            id: 101,
            project: Some("demo-project".into()),
            status: TicketStatus::Done
        })
    );
    let reply = plan(Action::Reply {
        item: item(),
        text: " Hello ".into(),
    });
    assert_eq!(
        reply,
        Some(OpenProjectCall::Comment {
            id: 101,
            text: "Hello".into()
        })
    );
    assert_eq!(
        plan(Action::SetPriority {
            item: item(),
            priority: cockpit_core::Priority::High
        }),
        Some(OpenProjectCall::Priority {
            id: 101,
            priority: cockpit_core::Priority::High
        })
    );
    // Only what changed goes out.
    assert_eq!(
        plan(Action::EditTicket {
            item: item(),
            title: "New".into(),
            description: ws.item(&item()).unwrap().description.clone(),
        }),
        Some(OpenProjectCall::Fields {
            id: 101,
            subject: Some("New".into()),
            description: None
        })
    );
    assert_eq!(
        plan(Action::AssignTicket {
            item: item(),
            person: cockpit_core::Person::new("Bob Builder", "BB"),
        }),
        Some(OpenProjectCall::Assign {
            id: 101,
            who: OpenProjectAssignee::Named {
                name: "Bob Builder".into(),
                project: "demo-project".into()
            }
        })
    );
    let version = cockpit_core::Sprint {
        id: "8".into(),
        name: "Release 2.0".into(),
        state: SprintState::Future,
        start: String::new(),
        end: String::new(),
    };
    assert_eq!(
        plan(Action::MoveToSprint {
            item: item(),
            sprint: Some(version)
        }),
        Some(OpenProjectCall::Version {
            id: 101,
            version: Some(8)
        })
    );
    assert_eq!(
        plan(Action::MoveToSprint {
            item: item(),
            sprint: None
        }),
        Some(OpenProjectCall::Version {
            id: 101,
            version: None
        })
    );
    // Local actions on the same ticket stay local.
    assert_eq!(plan(Action::MarkDone { item: item() }), None);

    // The way out is `Services::execute`; the comment reaches the activities.
    Mock::given(method("POST"))
        .and(path("/api/v3/work_packages/101/activities"))
        .and(wiremock::matchers::body_json(
            json!({"comment": {"raw": "Hello"}}),
        ))
        .respond_with(ResponseTemplate::new(201).set_body_raw("{}", "application/hal+json"))
        .expect(1)
        .mount(&s)
        .await;
    let call = Outbound::Ticket(TicketCall::OpenProject(reply.unwrap()));
    svc.execute(&call).await.unwrap();
    // A service that is not the connected one refuses it.
    let off = Services::default();
    assert!(matches!(off.execute(&call).await, Err(Error::Coded(_))));
}

#[tokio::test]
async fn openproject_reads_the_project_status_override_and_keeps_the_native_name() {
    let s = instance().await;
    let mut svc = service(&s, &["demo-project"]);
    svc.client = client(&s).with_status_overrides(
        serde_json::from_str(r#"{"demo-project":{"In progress":"Review"}}"#).unwrap(),
    );
    let loaded = fetch(
        &Services {
            tickets: Some(TicketService::OpenProject(svc)),
            ..Default::default()
        },
        &Workspace::default(),
    )
    .await;
    let item = loaded
        .items
        .iter()
        .find(|item| item.key == "OP-101")
        .unwrap();
    assert_eq!(item.status, TicketStatus::Review);
    assert_eq!(item.source_status_from_details(), Some("In progress"));
}

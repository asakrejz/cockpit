use cockpit_core::{ME_MARK, Priority, ReasonKind, Scope, Source, SprintState, TicketStatus};

use super::dto::{Activity, Collection, Link, Project, Status, Version, WorkPackage, id_of};
use super::*;

const TODAY: i64 = 1_715_644_800; // 2024-05-14

fn json<T: serde::de::DeserializeOwned>(text: &str) -> T {
    serde_json::from_str(text).expect("the fixture reads")
}

#[test]
fn a_closed_status_is_done_and_the_open_ones_are_told_apart_by_name() {
    // The flag decides, whatever the status is called.
    assert_eq!(status_of("Closed", true), TicketStatus::Done);
    assert_eq!(status_of("In progress", true), TicketStatus::Done);
    assert_eq!(status_of("Rejected", true), TicketStatus::Done);
    // Waiting for a review or a test.
    for name in ["In review", "In testing", "Developed", "Code Review"] {
        assert_eq!(status_of(name, false), TicketStatus::Review, "{name}");
    }
    // Work has begun.
    for name in ["In progress", "In development", "Doing", "Started"] {
        assert_eq!(status_of(name, false), TicketStatus::InProgress, "{name}");
    }
    // Everything before: the default statuses of a new instance and an unknown one.
    for name in [
        "New",
        "In specification",
        "Specified",
        "Confirmed",
        "To be scheduled",
        "Scheduled",
        "On hold",
        "Something custom",
        "",
    ] {
        assert_eq!(status_of(name, false), TicketStatus::Open, "{name}");
    }
}

#[test]
fn priorities_follow_the_default_names_and_unknown_ones_are_medium() {
    assert_eq!(priority_of("Immediate"), Priority::Highest);
    assert_eq!(priority_of("High"), Priority::High);
    assert_eq!(priority_of("Normal"), Priority::Medium);
    assert_eq!(priority_of("Low"), Priority::Low);
    assert_eq!(priority_of("Trivial"), Priority::Lowest);
    assert_eq!(priority_of("Whenever"), Priority::Medium);
}

fn version(status: &str, start: Option<&str>) -> Version {
    Version {
        id: 7,
        name: "Release 1.0".into(),
        status: status.into(),
        start_date: start.map(str::to_string),
        end_date: Some("2024-06-30".into()),
    }
}

#[test]
fn a_version_is_closed_planned_or_active() {
    let state = |status, start| version_to_sprint(&version(status, start), TODAY).state;
    assert_eq!(state("closed", Some("2024-01-01")), SprintState::Closed);
    // Still worked on: open, and locked (no new work packages, but not finished).
    assert_eq!(state("open", Some("2024-05-01")), SprintState::Active);
    assert_eq!(state("locked", Some("2024-05-14")), SprintState::Active);
    assert_eq!(state("open", None), SprintState::Active);
    assert_eq!(state("open", Some("2024-05-15")), SprintState::Future);
    // A date that cannot be read does not make it a planned one.
    assert_eq!(state("open", Some("soon")), SprintState::Active);
    let s = version_to_sprint(&version("open", Some("2024-05-01")), TODAY);
    assert_eq!(
        (
            s.id.as_str(),
            s.name.as_str(),
            s.start.as_str(),
            s.end.as_str()
        ),
        ("7", "Release 1.0", "2024-05-01", "2024-06-30")
    );
    assert_eq!(s.jira_id(), Some(7), "the number is what a move will need");
}

#[test]
fn an_address_ends_in_the_number_of_the_resource() {
    assert_eq!(id_of("/api/v3/statuses/7"), Some(7));
    assert_eq!(id_of("/api/v3/users/12/"), Some(12));
    assert_eq!(id_of("/api/v3/users/me"), None);
    assert_eq!(id_of(""), None);
    assert_eq!(Link::default().id(), None);
}

struct Data {
    statuses: Vec<Status>,
    projects: Vec<Project>,
    versions: Vec<Version>,
    packages: Vec<WorkPackage>,
}

fn data() -> Data {
    Data {
        statuses: json::<Collection<Status>>(include_str!("../../tests/fixtures/op_statuses.json"))
            .into_elements(),
        projects: json::<Collection<Project>>(include_str!(
            "../../tests/fixtures/op_projects.json"
        ))
        .into_elements(),
        versions: json::<Collection<Version>>(include_str!(
            "../../tests/fixtures/op_versions.json"
        ))
        .into_elements(),
        packages: json::<Collection<WorkPackage>>(include_str!(
            "../../tests/fixtures/op_work_packages_demo.json"
        ))
        .into_elements(),
    }
}

fn look(d: &Data) -> Lookups<'_> {
    Lookups {
        me: 5,
        statuses: &d.statuses,
        projects: &d.projects,
        versions: &d.versions,
        today_s: TODAY,
        site: "https://openproject.example.com",
    }
}

#[test]
fn a_work_package_assigned_to_me_is_mine_with_everything_mapped() {
    let d = data();
    let item = work_package_to_item(&d.packages[0], &look(&d));
    assert_eq!(item.key, "OP-101");
    assert_eq!(item.id, "op-101");
    assert_eq!(item.source, Source::OpenProject);
    assert_eq!(item.title, "Login page shows a blank screen");
    assert_eq!(item.description, "Steps:\n\n1. Open `/login`\n2. Wait");
    assert!(item.description_rich.is_none());
    assert_eq!(
        (item.scope, item.reason),
        (Scope::Mine, ReasonKind::Assigned)
    );
    assert!(item.owner.me);
    assert_eq!(item.status, TicketStatus::InProgress);
    assert_eq!(item.priority, Priority::High);
    assert_eq!(item.issue_type.as_deref(), Some("Bug"));
    assert_eq!(item.reporter.as_deref(), Some("Bob Builder"));
    assert_eq!(item.due.as_deref(), Some("2024-05-20"));
    assert_eq!(item.updated_ms, Some(1_715_679_000_000));
    assert_eq!(
        item.url.as_deref(),
        Some("https://openproject.example.com/work_packages/101")
    );
    let version = item.sprint.as_ref().expect("a version");
    assert_eq!(
        (version.name.as_str(), version.state),
        ("Release 1.0", SprintState::Active)
    );
    let project = item.open_project.as_ref().expect("a project");
    assert_eq!(
        (project.id.as_str(), project.name.as_str()),
        ("demo-project", "Demo project")
    );
    assert_eq!(item.project(), Some("demo-project"));
}

#[test]
fn an_unassigned_work_package_is_the_teams_and_my_own_authorship_is_marked() {
    let d = data();
    let item = work_package_to_item(&d.packages[1], &look(&d));
    assert_eq!(
        (item.scope, item.reason),
        (Scope::Team, ReasonKind::Comment)
    );
    assert!(item.owner.nobody);
    assert_eq!(item.status, TicketStatus::Open);
    assert_eq!(item.priority, Priority::Medium);
    assert_eq!(item.reporter.as_deref(), Some(ME_MARK));
    assert!(item.sprint.is_none() && item.due.is_none());
    assert_eq!(item.description, "");
}

#[test]
fn a_status_the_list_lacks_still_maps_by_its_title_and_an_unknown_project_by_its_number() {
    let mut d = data();
    d.statuses.clear();
    d.projects.clear();
    d.versions.clear();
    let item = work_package_to_item(&d.packages[0], &look(&d));
    assert_eq!(item.status, TicketStatus::InProgress);
    assert!(
        item.sprint.is_none(),
        "a version nobody listed is no section"
    );
    let project = item.open_project.as_ref().unwrap();
    assert_eq!(
        (project.id.as_str(), project.name.as_str()),
        ("3", "Demo project")
    );
}

#[test]
fn a_closed_status_makes_the_ticket_done() {
    let d = data();
    let mut wp = work_package_to_item(&d.packages[0], &look(&d));
    assert_ne!(wp.status, TicketStatus::Done);
    let mut closed = data();
    closed.packages[0].links.status = Link {
        href: Some("/api/v3/statuses/12".into()),
        title: Some("Closed".into()),
    };
    wp = work_package_to_item(&closed.packages[0], &look(&closed));
    assert_eq!(wp.status, TicketStatus::Done);
}

#[test]
fn comments_skip_entries_without_text_and_mark_my_own() {
    let list: Vec<Activity> =
        json::<Collection<Activity>>(include_str!("../../tests/fixtures/op_activities_101.json"))
            .into_elements();
    let comments = comments_to_core(&list, 5);
    assert_eq!(
        comments.len(),
        2,
        "the change without a comment is left out"
    );
    assert_eq!(comments[0].text, "I can reproduce this on **Firefox**.");
    assert_eq!(comments[0].author.name, "Bob Builder");
    assert!(!comments[0].own);
    assert_eq!(comments[0].created_ms, Some(1_715_421_600_000));
    assert!(comments[1].own && comments[1].author.me);
    assert!(comments.iter().all(|c| c.rich.is_none()));
}

#[test]
fn the_key_names_the_work_package_like_a_jira_key() {
    assert_eq!(item_key(7), "OP-7");
    assert_eq!(
        cockpit_core::link::ticket_keys("Fixes OP-7 and BAU-1"),
        ["OP-7", "BAU-1"]
    );
}

#[test]
fn the_number_of_a_work_package_is_read_back_from_its_key() {
    assert_eq!(work_package_id(&item_key(205)), Some(205));
    for bad in ["", "OP-", "OP-x", "OP-1-2", "BAU-1", "op-1", "OP-+1", "205"] {
        assert_eq!(work_package_id(bad), None, "{bad}");
    }
}

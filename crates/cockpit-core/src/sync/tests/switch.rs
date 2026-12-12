//! A source that is switched off: what it delivered goes away.

use super::*;

fn off(source: Source) -> Remote {
    Remote {
        sources: vec![SourceData {
            source,
            outcome: Outcome::Off,
        }],
    }
}

#[test]
fn a_switched_off_source_loses_its_entries_their_state_and_nothing_else() {
    let mut ws = synced(&jira(vec![
        ticket("ABC-1", "Eins"),
        ticket("ABC-2", "Zwei"),
    ]));
    ws = merge(
        &ws,
        &github(vec![pr_item(7)], vec![review(7, files(&[]))]),
        T,
    )
    .0;
    // An entry no service delivered.
    ws.items.push(ticket("LOCAL-1", "Nur hier"));
    ws.apply(
        Action::Snooze {
            item: "abc-1".into(),
            until_ms: None,
        },
        Actor::User,
        T,
    )
    .unwrap();
    assert!(ws.sync.holds(Source::Jira, &ws.items));

    let (after, changes) = merge(&ws, &off(Source::Jira), T + 1);
    assert!(after.item("abc-1").is_none() && after.item("abc-2").is_none());
    assert!(after.item("local-1").is_some());
    assert!(after.item("gh-a-x-7").is_some() && after.review(7).is_some());
    assert!(after.snoozed.is_empty());
    assert!(after.sync.state_of(Source::Jira).is_none());
    assert!(after.sync.state_of(Source::GitHub).is_some());
    assert!(!after.sync.holds(Source::Jira, &after.items));
    assert_eq!(changes.len(), 2, "{changes:?}");

    // Nothing is left to remove.
    let (again, changes) = merge(&after, &off(Source::Jira), T + 2);
    assert_eq!(again, after);
    assert!(changes.is_empty());
}

#[test]
fn switching_off_github_projects_forgets_the_project_fields() {
    let loaded = Remote {
        sources: vec![SourceData {
            source: Source::GitHubProject,
            outcome: Outcome::Loaded(Loaded {
                projects: vec![crate::ProjectMeta {
                    id: "PVT_1".into(),
                    owner: "acme".into(),
                    number: 3,
                    title: String::new(),
                    url: String::new(),
                    fields: Vec::new(),
                    status_field: None,
                    status_overrides: Default::default(),
                }],
                ..Loaded::default()
            }),
        }],
    };
    let ws = synced(&loaded);
    assert!(ws.sync.holds(Source::GitHubProject, &ws.items));
    let (after, _) = merge(&ws, &off(Source::GitHubProject), T + 1);
    assert!(after.sync.projects.is_empty());
    assert!(!after.sync.holds(Source::GitHubProject, &after.items));
}

#[test]
fn sample_data_is_not_held_by_a_source() {
    let ws = demo::seed();
    for source in [Source::Jira, Source::GitHubProject] {
        assert!(!ws.sync.holds(source, &ws.items), "{source:?}");
    }
}

#[test]
fn an_older_state_still_counts_as_set_up_after_a_source_is_switched_off() {
    let mut ws = synced(&jira(vec![ticket("ABC-1", "Eins")]));
    ws.setup_finished = None;
    assert!(ws.setup_finished());
    let (after, _) = merge(&ws, &off(Source::Jira), T + 1);
    assert!(after.items.is_empty());
    assert!(after.setup_finished());
}

#[test]
fn switching_off_a_source_does_not_finish_an_open_setup() {
    let (after, _) = merge(&Workspace::default(), &off(Source::Jira), T);
    assert_eq!(after.setup_finished, None);
}

use super::*;
use crate::demo;

#[test]
fn every_source_offers_exactly_its_features() {
    const Y: bool = true;
    const N: bool = false;
    // The columns: Jira, GitHub Projects, GitHub pull requests, OpenProject.
    let all = [
        Source::Jira,
        Source::GitHubProject,
        Source::GitHub,
        Source::OpenProject,
    ]
    .map(Capabilities::of);
    let [jira, project, pulls, open_project] = all;
    let has = |feature: fn(Capabilities) -> bool| all.map(feature);
    assert_eq!(has(|c| c.comment), [Y, Y, N, Y]);
    assert_eq!(has(|c| c.change_status), [Y, Y, N, Y]);
    assert_eq!(has(|c| c.set_priority), [Y, Y, N, Y]);
    assert_eq!(has(|c| c.edit_labels), [N, Y, N, N]);
    assert_eq!(has(|c| c.close_reopen), [N, Y, N, N]);
    assert_eq!(has(|c| c.edit_text), [Y, Y, N, Y]);
    assert_eq!(has(|c| c.draft_items), [N, Y, N, N]);
    assert_eq!(has(|c| c.project_fields), [N, Y, N, N]);
    assert_eq!(has(|c| c.attachments), [Y, N, N, N]);
    assert_eq!(has(|c| c.markdown), [N, Y, N, Y]);
    assert_eq!(has(|c| c.moves_between_sprints()), [Y, N, N, Y]);

    assert_eq!(
        [
            jira.assign,
            project.assign,
            pulls.assign,
            open_project.assign
        ],
        [
            Some(AssigneesOf::Project),
            Some(AssigneesOf::Repository),
            None,
            Some(AssigneesOf::Project)
        ]
    );
    assert_eq!(
        [
            jira.iteration,
            project.iteration,
            pulls.iteration,
            open_project.iteration
        ],
        [
            Some(IterationKind::Sprint),
            Some(IterationKind::ProjectField),
            None,
            Some(IterationKind::Version)
        ]
    );
    let creation = |issue_types, required_fields, repository, initial_status| {
        Some(Creation {
            issue_types,
            required_fields,
            repository,
            initial_status,
        })
    };
    assert_eq!(
        [
            jira.create,
            project.create,
            pulls.create,
            open_project.create
        ],
        [
            creation(Y, Y, N, N),
            creation(N, N, Y, Y),
            None,
            creation(Y, Y, N, N)
        ]
    );
}

#[test]
fn pull_requests_are_no_ticket_provider() {
    assert_eq!(Capabilities::of(Source::GitHub), Capabilities::NONE);
}

#[test]
fn an_entry_has_the_features_of_its_source() {
    let w = demo::workspace();
    for item in &w.items {
        assert_eq!(item.capabilities(), Capabilities::of(item.source));
    }
}

#[test]
fn a_provider_has_the_features_of_its_source() {
    for provider in crate::TicketProvider::ALL {
        assert_eq!(provider.capabilities(), Capabilities::of(provider.source()));
    }
}

#[test]
fn open_project_writes_what_its_module_sends() {
    let c = Capabilities::of(Source::OpenProject);
    assert_eq!(c.iteration, Some(IterationKind::Version));
    assert!(c.moves_between_sprints());
    // Versions are not sprints of a board, labels and issue states are GitHub's.
    assert!(!c.edit_labels && !c.close_reopen && !c.draft_items && !c.project_fields);
    assert!(!c.attachments && c.markdown);
}

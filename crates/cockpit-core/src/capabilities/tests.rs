use super::*;
use crate::demo;

#[test]
fn every_source_offers_exactly_its_features() {
    const Y: bool = true;
    const N: bool = false;
    let jira = Capabilities::of(Source::Jira);
    let project = Capabilities::of(Source::GitHubProject);
    let pulls = Capabilities::of(Source::GitHub);
    // Feature, Jira, GitHub Projects, GitHub pull requests.
    let flags = [
        (
            "comment",
            [Y, Y, N],
            [jira, project, pulls].map(|c| c.comment),
        ),
        (
            "change status",
            [Y, Y, N],
            [jira, project, pulls].map(|c| c.change_status),
        ),
        (
            "set priority",
            [Y, Y, N],
            [jira, project, pulls].map(|c| c.set_priority),
        ),
        (
            "edit labels",
            [N, Y, N],
            [jira, project, pulls].map(|c| c.edit_labels),
        ),
        (
            "close and reopen",
            [N, Y, N],
            [jira, project, pulls].map(|c| c.close_reopen),
        ),
        (
            "edit text",
            [Y, Y, N],
            [jira, project, pulls].map(|c| c.edit_text),
        ),
        (
            "draft items",
            [N, Y, N],
            [jira, project, pulls].map(|c| c.draft_items),
        ),
        (
            "project fields",
            [N, Y, N],
            [jira, project, pulls].map(|c| c.project_fields),
        ),
        (
            "attachments",
            [Y, N, N],
            [jira, project, pulls].map(|c| c.attachments),
        ),
        (
            "markdown",
            [N, Y, N],
            [jira, project, pulls].map(|c| c.markdown),
        ),
        (
            "moves between sprints",
            [Y, N, N],
            [jira, project, pulls].map(|c| c.moves_between_sprints()),
        ),
    ];
    for (feature, wanted, got) in flags {
        assert_eq!(got, wanted, "{feature}");
    }

    assert_eq!(
        [jira.assign, project.assign, pulls.assign],
        [
            Some(AssigneesOf::Project),
            Some(AssigneesOf::Repository),
            None
        ]
    );
    assert_eq!(
        [jira.iteration, project.iteration, pulls.iteration],
        [
            Some(IterationKind::Sprint),
            Some(IterationKind::ProjectField),
            None
        ]
    );
    let creation = |issue_types, required_fields| {
        Some(Creation {
            issue_types,
            required_fields,
        })
    };
    assert_eq!(
        [jira.create, project.create, pulls.create],
        [creation(Y, Y), creation(N, N), None]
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

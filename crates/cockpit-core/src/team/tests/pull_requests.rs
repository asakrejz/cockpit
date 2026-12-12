use super::*;
use crate::{AgentReport, Closure, PullRequestRef, RepoResult, RunKind, RunRepoState};

fn report_repos(w: &mut Workspace, states: &[(&str, RunRepoState)]) {
    w.report_agent(
        "BAU-150",
        AgentReport::Repos {
            repos: states
                .iter()
                .map(|(repo, state)| RepoResult {
                    repo: (*repo).into(),
                    state: *state,
                    files: Vec::new(),
                    reason: None,
                })
                .collect(),
        },
        0,
    )
    .unwrap();
}

fn finish(w: &mut Workspace) {
    w.report_agent(
        "BAU-150",
        AgentReport::Done {
            summary: cockpit_i18n::Msg::raw("Finished"),
        },
        0,
    )
    .unwrap();
}

fn start(repos: &[&str]) -> Workspace {
    let mut w = demo::workspace();
    w.start_agent(
        "BAU-150",
        AgentOptions {
            repos: repos.iter().map(|repo| (*repo).into()).collect(),
            ..direct()
        },
    )
    .unwrap();
    w
}

fn pending(w: &Workspace) -> Option<Stuck> {
    stuck(w)
        .into_iter()
        .find(|s| s.key == "BAU-150" && s.kind == StuckKind::PullRequestReady)
}

fn book(w: &mut Workspace, repo: &str) {
    w.pull_request_created(
        "BAU-150",
        repo,
        PullRequestRef {
            number: 42,
            ..PullRequestRef::default()
        },
    );
}

#[test]
fn a_finished_pushed_branch_points_to_the_run_and_is_assigned_to_me() {
    let mut w = start(&["acme/app"]);
    // The ticket belongs to somebody else; the pull request still needs my decision.
    w.assign("bau150", &Person::new("Example User", "EU"), 0);
    report_repos(&mut w, &[("acme/app", RunRepoState::Pushed)]);
    assert!(pending(&w).is_none(), "the run is still in progress");
    finish(&mut w);

    let entry = pending(&w).unwrap();
    assert_eq!(entry.who, Person::me());
    assert_eq!(entry.pull_request_run.as_deref(), Some("BAU-150"));
    assert!(w.check_pull_request("BAU-150", "acme/app").is_ok());
    let list = members(&w);
    assert!(stuck_of(stuck(&w), Some(member(&list, "Du"))).contains(&entry));

    book(&mut w, "acme/app");
    assert!(pending(&w).is_none());
}

#[test]
fn unchanged_refused_or_unknown_repositories_need_no_pull_request() {
    let mut w = start(&["acme/app", "acme/web"]);
    report_repos(
        &mut w,
        &[
            ("acme/app", RunRepoState::Unchanged),
            ("acme/web", RunRepoState::Refused),
        ],
    );
    finish(&mut w);
    assert!(pending(&w).is_none());

    let mut w = start(&[]);
    finish(&mut w);
    assert!(pending(&w).is_none());
}

#[test]
fn another_pushed_repo_stays_actionable_until_its_pr_is_booked_or_the_run_closes() {
    let mut w = start(&["acme/app", "acme/web"]);
    report_repos(
        &mut w,
        &[
            ("acme/app", RunRepoState::Pushed),
            ("acme/web", RunRepoState::Pushed),
        ],
    );
    finish(&mut w);
    book(&mut w, "acme/app");
    assert!(pending(&w).is_some());
    let mut all_booked = w.clone();
    book(&mut all_booked, "acme/web");
    assert!(pending(&all_booked).is_none());

    let mut ticket_closed = w.clone();
    ticket_closed.set_status("bau150", TicketStatus::Done);
    assert!(pending(&ticket_closed).is_none());

    w.close_run("BAU-150", Closure::Closed).unwrap();
    assert!(pending(&w).is_none());
}

#[test]
fn a_review_run_is_never_actionable_for_pull_request_creation() {
    let mut w = start(&["acme/app"]);
    report_repos(&mut w, &[("acme/app", RunRepoState::Pushed)]);
    finish(&mut w);
    // Even if saved data has a pushed repo, a review is not an implementation.
    let run = w
        .runs
        .iter_mut()
        .find(|r| r.ticket_key == "BAU-150")
        .unwrap();
    run.kind = RunKind::ReviewPr {
        review: PrKey::new("acme/app", 27),
    };
    assert!(pending(&w).is_none());
}

#[test]
fn a_legacy_pull_request_number_is_not_a_new_pull_request() {
    let mut w = start(&["acme/app"]);
    finish(&mut w);
    let run = w
        .runs
        .iter_mut()
        .find(|r| r.ticket_key == "BAU-150")
        .unwrap();
    run.repos.clear();
    run.pr_number = Some(42);
    assert!(pending(&w).is_none());
}

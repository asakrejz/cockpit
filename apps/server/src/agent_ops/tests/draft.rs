//! Ticket drafts of the real agent: fake `docker`, a local Git remote, no real service. The clone
//! must be mounted read-only, the container must get no GitHub token, nothing may be pushed, and
//! the proposal is only stored locally.

use super::*;
use cockpit_core::{DraftKind, DraftState, DraftTarget, Priority, TicketDraft};

fn jira() -> DraftTarget {
    DraftTarget::Jira {
        project: "BAU".into(),
        issue_types: vec!["Task".into(), "Bug".into()],
    }
}

async fn start(w: &World, target: DraftTarget, text: &str) -> Result<(), String> {
    w.action(Action::StartTicketDraft {
        target,
        text: text.into(),
        checkout: Default::default(),
    })
    .await
}

fn draft(w: &World, kind: DraftKind) -> TicketDraft {
    w.ws().ticket_draft(kind).unwrap().clone()
}

fn over(kind: DraftKind) -> impl Fn(&Workspace) -> bool {
    move |ws| ws.ticket_draft(kind).is_some_and(|d| !d.is_running())
}

/// The "container": keeps what it got, then reports a step, a proposal and the result.
const SCENARIO: &str = r###"for a in "$@"; do case "$a" in *:/job:ro) job="${a%%:/job:ro}";; esac; done
cp "$job/job.json" "$d/job-copy.json"
env > "$d/env-all.log"
ls "$clone" > "$d/clone.log"
git -C "$clone" remote > "$d/remote.log"
printf '%s\n' \
 '{"t":"step","title":"Read file","text":"README.md","tokens_in":1000,"tokens_out":200,"ms":500}' \
 '{"t":"draft","title":"Saving fails","description":"## Problem\n\nIt does not save.","issue_type":"bug","priority":"high"}' \
 '{"t":"result","text":"Ticket draft written.","branch":"","commit":""}'
exit 0
"###;

fn run_line(w: &World) -> String {
    w.log("calls.log")
        .lines()
        .find(|l| l.starts_with("run "))
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn a_jira_draft_reads_the_default_repo_and_only_stores_the_proposal() {
    let w = world(true);
    w.write("scenario-plan.sh", SCENARIO);
    let branches_before = w.branches();
    let items_before = w.ws().items.len();

    let problem = format!("Saving fails. The log shows {TOKEN}");
    start(&w, jira(), &problem).await.unwrap();
    assert_eq!(draft(&w, DraftKind::Jira).checkout.repo, "firma/app");
    w.wait("draft finished", over(DraftKind::Jira)).await;
    w.wait_for_end().await;

    let d = draft(&w, DraftKind::Jira);
    assert_eq!(d.state, DraftState::Done, "{d:#?}");
    let p = d.proposal().unwrap();
    assert_eq!(
        (p.title.as_str(), p.issue_type.as_str()),
        ("Saving fails", "Bug")
    );
    assert_eq!(p.description, "## Problem\n\nIt does not save.");
    assert_eq!(p.priority, Some(Priority::High));
    assert_eq!((d.steps, d.usage.input_tokens), (1, 1000));

    // Read-only clone of the default repo, without a remote.
    let line = run_line(&w);
    assert!(line.contains(":/work:ro"), "{line}");
    assert!(!line.contains(":/work "), "{line}");
    assert!(w.log("clone.log").contains("README.md"));
    assert_eq!(w.log("remote.log").trim(), "");
    // No GitHub token anywhere, and the key pasted into the description stays out of the job.
    for (name, text) in [
        ("arguments", w.log("calls.log")),
        ("environment", w.log("env-all.log")),
        ("job", w.log("job-copy.json")),
    ] {
        assert!(!text.contains(GITHUB), "token in {name}");
    }
    assert!(!w.log("job-copy.json").contains(TOKEN));
    let job: serde_json::Value = serde_json::from_str(&w.log("job-copy.json")).unwrap();
    assert_eq!(job["mode"], "draft");
    assert_eq!(job["repo"], "firma/app");
    assert_eq!(job["draft"]["kind"], "jira");
    assert_eq!(job["draft"]["project"], "BAU");
    assert_eq!(
        job["draft"]["issue_types"],
        serde_json::json!(["Task", "Bug"])
    );
    assert!(
        job["draft"]["problem"]
            .as_str()
            .unwrap()
            .starts_with("Saving fails.")
    );
    // Nothing was pushed, no ticket appeared, the clone is gone.
    assert_eq!(w.branches(), branches_before);
    assert_eq!(w.ws().items.len(), items_before);
    let left = std::fs::read_dir(w.state.agent_dir().join("runs"))
        .map(|r| r.count())
        .unwrap_or(0);
    assert_eq!(left, 0);
}

#[tokio::test]
async fn an_issue_draft_reads_the_repo_of_the_issue() {
    let w = world(true);
    w.write("scenario-plan.sh", SCENARIO);
    let state = with_repos(
        &w,
        vec![
            cockpit_core::AgentRepo::new("firma/app"),
            cockpit_core::AgentRepo::new("firma/web"),
        ],
        Some("firma/app"),
    );
    let w = World { state, ..w };

    let target = DraftTarget::Project {
        project: "PVT_dummy".into(),
        repo: "firma/web".into(),
    };
    start(&w, target, "The page is blank.").await.unwrap();
    w.wait("draft finished", over(DraftKind::Project)).await;
    w.wait_for_end().await;

    let d = draft(&w, DraftKind::Project);
    assert_eq!(d.state, DraftState::Done, "{d:#?}");
    assert_eq!(
        (d.checkout.repo.as_str(), d.checkout.base_branch.as_str()),
        ("firma/web", "main")
    );
    // A GitHub issue has no issue type of the Jira kind.
    assert_eq!(d.proposal().unwrap().issue_type, "");
    let job: serde_json::Value = serde_json::from_str(&w.log("job-copy.json")).unwrap();
    assert_eq!(job["draft"]["kind"], "project");
    assert_eq!(job["repo"], "firma/web");
}

#[tokio::test]
async fn a_draft_without_a_proposal_fails_with_the_reason() {
    let w = world(true);
    w.write(
        "scenario-plan.sh",
        r#"printf '%s\n' "{\"t\":\"error\",\"text\":\"The endpoint said no to $ANTHROPIC_AUTH_TOKEN\"}"
exit 1
"#,
    );
    start(&w, jira(), "Saving fails.").await.unwrap();
    w.wait("draft failed", over(DraftKind::Jira)).await;
    w.wait_for_end().await;
    let d = draft(&w, DraftKind::Jira);
    assert_eq!(d.state, DraftState::Failed);
    let reason = german(&d.ended);
    assert!(reason.contains("The endpoint said no"), "{reason}");
    assert!(!reason.contains(TOKEN), "{reason}");

    // A result without a proposal is a failure too, and the finished one is replaced.
    w.write(
        "scenario-plan.sh",
        r#"printf '%s\n' '{"t":"result","text":"nothing","branch":"","commit":""}'
exit 0
"#,
    );
    lock(&w.state.inner.agent.failed).clear();
    // The key of a draft carries the time of its start.
    tokio::time::sleep(Duration::from_millis(5)).await;
    start(&w, jira(), "Saving fails.").await.unwrap();
    w.wait("second draft failed", over(DraftKind::Jira)).await;
    w.wait_for_end().await;
    assert_eq!(w.ws().drafts.len(), 1);
    assert!(draft(&w, DraftKind::Jira).proposal().is_none());
}

#[tokio::test]
async fn discarding_a_working_draft_ends_its_container() {
    let w = world(true);
    w.write(
        "scenario-plan.sh",
        r#"while [ ! -e "$d/stopped-$name" ]; do sleep 0.05; done
exit 137
"#,
    );
    start(&w, jira(), "Saving fails.").await.unwrap();
    w.wait("container runs", |_| w.log("calls.log").contains("run "))
        .await;
    // A second one of the same kind has to wait.
    assert!(start(&w, jira(), "Another problem.").await.is_err());
    let key = draft(&w, DraftKind::Jira).key;
    w.action(Action::DiscardTicketDraft { draft: key.clone() })
        .await
        .unwrap();
    w.wait_for_end().await;
    let prefix = format!("rm -f {}", agent_run::container_name_prefix(&key));
    assert!(w.log("calls.log").lines().any(|l| l.starts_with(&prefix)));
    assert!(w.ws().drafts.is_empty());
}

#[tokio::test]
async fn a_restart_ends_a_draft_that_was_at_work() {
    let w = world(true);
    start(&w, jira(), "Saving fails.").await.unwrap();
    let state = w.state.clone();
    tokio::task::spawn_blocking(move || state.agent_clean_up())
        .await
        .unwrap();
    let d = draft(&w, DraftKind::Jira);
    assert_eq!(d.state, DraftState::Failed);
    assert!(d.ended.is_some());
}

#[tokio::test]
async fn a_draft_needs_a_set_up_agent_and_a_repo_to_read() {
    let w = world(false);
    assert!(start(&w, jira(), "Saving fails.").await.is_err());
    assert!(w.ws().drafts.is_empty());

    let w = world(true);
    let state = with_repos(
        &w,
        vec![
            cockpit_core::AgentRepo::new("firma/app"),
            cockpit_core::AgentRepo::new("firma/web"),
        ],
        None,
    );
    let w = World { state, ..w };
    let err = start(&w, jira(), "Saving fails.").await.unwrap_err();
    assert!(err.contains("Standard-Repo"), "{err}");
    assert!(w.ws().drafts.is_empty());
}

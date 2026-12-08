//! The sample data of the stories: entries of `cockpit_core::demo`, the same data that
//! `COCKPIT_SEED=demo` starts the app with. A story that shows real Cockpit data takes its
//! entries from here, so the playground shows what the app really shows.

use cockpit_core::agent::{AgentRun, RunState};
use cockpit_core::demo::DEMO_REPO;
use cockpit_core::review::{FileDiff, LineKind, Review};
use cockpit_core::{Item, Workspace, demo};
use feature_ui::{DiffKind, DiffRow};

/// The sample workspace of the seed `COCKPIT_SEED=demo`.
fn workspace() -> Workspace {
    demo::seed()
}

/// The entry with this display key as lists show it (`BAU-142`, `acme/app#87`).
pub fn item(display_key: &str) -> Item {
    workspace()
        .items
        .into_iter()
        .find(|item| item.display_key() == display_key)
        .unwrap_or_else(|| panic!("sample entry {display_key} is missing"))
}

/// The review of the pull request `number` in the main repo of the sample data.
pub fn review(number: u32) -> Review {
    workspace()
        .reviews
        .into_iter()
        .find(|r| r.repo == DEMO_REPO && r.number == number)
        .unwrap_or_else(|| panic!("sample review #{number} is missing"))
}

/// The agent run of the sample ticket BAU-138 (finished, with five steps).
pub fn run() -> AgentRun {
    workspace()
        .runs
        .into_iter()
        .find(|r| r.ticket_key == "BAU-138")
        .expect("sample run BAU-138 is missing")
}

/// The steps of `run` with `done` steps finished: the step after them is the active one.
/// The run is shown as working, so the timeline marks it like the app does.
pub fn run_steps(run: &AgentRun, done: usize) -> Vec<cockpit_core::Step> {
    let mut run = run.clone();
    run.state = RunState::Running;
    run.completed = done;
    run.steps()
}

/// The lines of a file of a diff, as the diff view shows them.
pub fn diff_rows(file: &FileDiff) -> Vec<DiffRow> {
    file.lines
        .iter()
        .map(|line| DiffRow {
            no: line.no,
            kind: match line.kind {
                LineKind::Context => DiffKind::Context,
                LineKind::Add => DiffKind::Add,
                LineKind::Del => DiffKind::Del,
            },
            text: line.text.clone(),
        })
        .collect()
}

/// The file of a review by its name.
pub fn file<'a>(review: &'a Review, name: &str) -> &'a FileDiff {
    review
        .files
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("sample file {name} is missing"))
}

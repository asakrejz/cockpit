//! The jobs for follow-ups and the check.

use super::*;

/// What a follow-up job gets as input, read from GitHub by the backend when the run starts
/// (limited in amount and size, see `cockpit_integrations::github::followup`). These are texts of
/// third parties: the runner puts them into the prompt as data.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FollowupJob {
    /// `review_comments` or `failed_checks`.
    pub kind: &'static str,
    pub review: u32,
    /// The repo (`owner/name`) of the pull request.
    pub repo: String,
    pub threads: Vec<followup::Thread>,
    pub notes: Vec<followup::ReviewNote>,
    pub checks: Vec<followup::FailedCheck>,
}

impl FollowupJob {
    pub fn to_json(&self) -> Value {
        json!({
            "kind": self.kind,
            "pull_request": self.review,
            "repo": self.repo,
            "threads": self.threads,
            "notes": self.notes,
            "checks": self.checks,
        })
    }
}

/// The job as JSON for the runner (`/job/job.json`). Contains no secrets – no token of GitHub, no
/// key of the endpoint (those never go into the job file).
pub fn job_json(
    ws: &Workspace,
    run: &AgentRun,
    mode: Mode,
    branch: &str,
    followup: Option<&FollowupJob>,
) -> Value {
    let item = ws.item_by_key(&run.ticket_key);
    let comments: Vec<String> = item
        .map(|i| {
            let lang = ws.language.unwrap_or_default();
            i.comments
                .iter()
                .rev()
                .take(10)
                .rev()
                .map(|c| {
                    let name = c.author.name_in(lang);
                    truncate(&format!("{name}: {}", c.text_in(lang)), 800)
                })
                .collect()
        })
        .unwrap_or_default();
    let mut hints: Vec<String> = Vec::new();
    if !run.options.hint.trim().is_empty() {
        hints.push(run.options.hint.trim().to_string());
    }
    // Hints that the user gave during the run, and their answers, in case the run restarts.
    let earlier: Vec<String> = run
        .messages
        .iter()
        .rev()
        .take(15)
        .rev()
        .map(|m| truncate(&m.text, 300))
        .collect();
    let rules = &run.rules;
    let instructions: Vec<String> = rules
        .instructions
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    json!({
        "mode": mode.id(),
        "ticket": {
            "key": run.ticket_key,
            "title": run.ticket_title,
            "description": truncate(item.map_or("", |i| i.description.as_str()), 6_000),
            "comments": comments,
        },
        "hints": hints,
        "plan_notes": run.plan_notes,
        "plan": run.agent_plan.as_ref().filter(|_| mode == Mode::Implement).map(|p| json!({
            "summary": p.summary, "files": p.files, "steps": p.steps,
        })),
        "earlier": if run.completed > 0 { earlier } else { Vec::new() },
        "rules": {
            "allowed_paths": rules.allowed_paths,
            "forbidden_paths": rules.forbidden_paths,
            "required_tests": rules.required_tests,
            "instructions": instructions,
        },
        "followup": followup.map(FollowupJob::to_json),
        "review": if mode == Mode::Review { review_input(ws, run) } else { None },
        "run_tests": run.options.run_tests,
        "branch": branch,
        "base_branch": run.options.base_branch,
        "repo": run.repo,
        // The agent writes plan, summary and comments in the language of the interface; commit
        // message and pull request text follow the language of the repo.
        "language": ws.language.unwrap_or_default().code(),
        "pr_language": ws.pr_text_language(run, run.options.pr_language).lang.code(),
        // A review is written in the language of the pull request, not of the interface.
        "review_language": run.options.review_language.map(|c| c.lang.code()),
    })
}

/// Largest diff text (characters) that goes into a review job; further files are left out.
const REVIEW_BUDGET: usize = 80_000;
/// Longest single line of the diff.
const REVIEW_LINE: usize = 300;
/// Most lines of one file.
const REVIEW_FILE_LINES: usize = 1_500;

/// What a review run gets to look at: title, description and the diff of the pull request, taken
/// from the state of the workspace (nothing is fetched from GitHub). These are texts of third
/// parties – the runner puts them into the prompt as data. Limited in size.
pub fn review_input(ws: &Workspace, run: &AgentRun) -> Option<Value> {
    let key = run.kind.review()?;
    let r = ws.review(&key)?;
    let mut budget = REVIEW_BUDGET;
    let mut files = Vec::new();
    let mut omitted = 0usize;
    for f in &r.files {
        if budget == 0 {
            omitted += 1;
            continue;
        }
        let mut lines = Vec::new();
        for l in f.lines.iter().take(REVIEW_FILE_LINES) {
            let text = truncate(&l.text, REVIEW_LINE);
            let cost = text.chars().count() + 12;
            if cost > budget {
                break;
            }
            budget -= cost;
            let kind = match l.kind {
                cockpit_core::LineKind::Add => "add",
                cockpit_core::LineKind::Del => "del",
                cockpit_core::LineKind::Context => "ctx",
            };
            lines.push(json!({ "no": l.no, "kind": kind, "text": text }));
        }
        files.push(json!({ "name": truncate(&f.name, 300), "lines": lines }));
    }
    Some(json!({
        "pull_request": r.number,
        "title": truncate(&r.title, 300),
        "description": truncate(&r.description, 6_000),
        "branch": truncate(&r.branch, 200),
        "base": truncate(&r.base, 200),
        "files": files,
        "omitted_files": omitted,
    }))
}

/// The job of a ticket draft. The problem description is a text of the person; the runner puts it
/// into the prompt as data.
pub fn draft_job(ws: &Workspace, draft: &TicketDraft) -> Value {
    let (project, issue_types) = match &draft.target {
        DraftTarget::Jira {
            project,
            issue_types,
        } => (project.clone(), issue_types.clone()),
        DraftTarget::Project { project, .. } => {
            let title = ws.sync.projects.iter().find(|p| &p.id == project);
            (
                title.map(|p| p.title.clone()).unwrap_or_default(),
                Vec::new(),
            )
        }
    };
    json!({
        "mode": Mode::Draft.id(),
        "ticket": { "key": "-", "title": "-" },
        "language": ws.language.unwrap_or_default().code(),
        "repo": draft.checkout.repo,
        "base_branch": draft.checkout.base_branch,
        "draft": {
            "kind": draft.kind().id(),
            "project": project,
            "repo": draft.checkout.repo,
            "issue_types": issue_types,
            "problem": draft.text,
        },
    })
}

/// The job for the reachability check. It carries the language of the interface, the runner
/// writes its hint in it.
pub fn check_job(language: cockpit_i18n::Lang) -> Value {
    json!({ "mode": "check", "language": language.code(), "ticket": { "key": "-", "title": "-" } })
}

/// The repos of a run in several repos for the runner (`repos` in the job file). Each repo is
/// cloned to `/work/<dir>` and has its own branch, base branch and rules; the runner tells the
/// agent about all of them. `guides` maps a repo to the path of its contribution guidelines.
pub fn repos_json(ws: &Workspace, run: &AgentRun, guides: &HashMap<String, &'static str>) -> Value {
    let list: Vec<Value> = run
        .repos
        .iter()
        .map(|r| {
            let instructions: Vec<String> = r
                .rules
                .instructions
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(str::to_string)
                .collect();
            json!({
                "repo": r.repo,
                "dir": r.dir(),
                "branch": run.branch_in(&r.repo),
                "base_branch": r.base_branch,
                "pr_language": ws.pr_text_language(run, r.pr_language).lang.code(),
                "contributing": guides.get(&r.repo).copied().unwrap_or(""),
                "rules": {
                    "allowed_paths": r.rules.allowed_paths,
                    "forbidden_paths": r.rules.forbidden_paths,
                    "required_tests": r.rules.required_tests,
                    "instructions": instructions,
                },
            })
        })
        .collect();
    Value::Array(list)
}

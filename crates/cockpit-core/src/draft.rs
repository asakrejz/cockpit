//! A ticket draft: the person describes a problem, the agent reads a checkout of a repo and
//! proposes title, description, issue type and priority. The proposal only fills the dialog for a
//! new ticket or issue; creating it is a separate action of the person.
//!
//! A draft is not a run on a ticket. It lives in [`Workspace::drafts`](crate::Workspace::drafts)
//! under a key of its own (`draft:jira:…`, `draft:project:…`): the colon appears neither in a Jira
//! key nor in `owner/repo#123`, so a draft never collides with a ticket.

use cockpit_i18n::{Msg, msg};
use serde::{Deserialize, Serialize};

use crate::agent::AgentReport;
use crate::model::{Priority, repo_name_valid};
use crate::usage::{AgentLimits, StopReason, Usage};

/// Longest problem description (characters).
pub const MAX_PROBLEM: usize = 8_000;
/// Longest title of a draft: what Jira takes as a summary.
pub const MAX_TITLE: usize = 255;
/// Longest description of a draft (characters).
pub const MAX_DESCRIPTION: usize = 8_000;
/// Most issue type names a Jira target carries.
pub const MAX_ISSUE_TYPES: usize = 50;
/// Longest name of an issue type.
const MAX_ISSUE_TYPE_NAME: usize = 100;
/// Longest progress line that is kept.
const MAX_PROGRESS: usize = 300;

/// The two places a draft can be for; at most one draft of each kind is kept.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum DraftKind {
    Jira,
    Project,
}

impl DraftKind {
    pub fn id(self) -> &'static str {
        match self {
            DraftKind::Jira => "jira",
            DraftKind::Project => "project",
        }
    }
}

/// What the draft is meant for.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum DraftTarget {
    /// A new ticket of the project `project` (a Jira key or an OpenProject identifier) of a
    /// provider with issue types. The agent picks one of `issue_types` (names as the provider
    /// lists them).
    Jira {
        project: String,
        #[serde(default)]
        issue_types: Vec<String>,
    },
    /// A new issue of `repo` for the GitHub project `project` (its node ID).
    Project { project: String, repo: String },
}

impl DraftTarget {
    pub fn kind(&self) -> DraftKind {
        match self {
            DraftTarget::Jira { .. } => DraftKind::Jira,
            DraftTarget::Project { .. } => DraftKind::Project,
        }
    }

    pub fn issue_types(&self) -> &[String] {
        match self {
            DraftTarget::Jira { issue_types, .. } => issue_types,
            DraftTarget::Project { .. } => &[],
        }
    }

    /// The target trimmed and checked; `None` if it names no usable project, repo or issue type.
    pub fn cleaned(&self) -> Option<DraftTarget> {
        match self {
            DraftTarget::Jira {
                project,
                issue_types,
            } => {
                let project = project.trim();
                let mut types: Vec<String> = Vec::new();
                for name in issue_types {
                    let name = name.trim();
                    if !name.is_empty()
                        && name.chars().count() <= MAX_ISSUE_TYPE_NAME
                        && !types.iter().any(|t| t == name)
                    {
                        types.push(name.to_string());
                    }
                }
                let ok = crate::is_project_id(project)
                    && !types.is_empty()
                    && types.len() <= MAX_ISSUE_TYPES;
                ok.then(|| DraftTarget::Jira {
                    project: project.to_string(),
                    issue_types: types,
                })
            }
            DraftTarget::Project { project, repo } => {
                let (project, repo) = (project.trim(), repo.trim());
                (!project.is_empty() && repo_name_valid(repo)).then(|| DraftTarget::Project {
                    project: project.to_string(),
                    repo: repo.to_string(),
                })
            }
        }
    }
}

/// The checkout the agent reads: a repo and the branch to look at. The backend sets it from its
/// configuration.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct DraftCheckout {
    #[serde(default)]
    pub repo: String,
    #[serde(default)]
    pub base_branch: String,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DraftState {
    /// The agent is at work (a container runs or is about to start).
    #[default]
    Running,
    /// The proposal is ready.
    Done,
    /// No proposal: [`TicketDraft::ended`] says why.
    Failed,
}

/// What the agent proposes.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct DraftText {
    pub title: String,
    /// Markdown.
    #[serde(default)]
    pub description: String,
    /// One of the issue types of a Jira target, or empty.
    #[serde(default)]
    pub issue_type: String,
    #[serde(default)]
    pub priority: Option<Priority>,
}

/// The shape both sides apply to a proposal (shared test cases `draft_cases.json` with the
/// runner): a one-line title, a description without control characters, an issue type from the
/// given names and a known priority. `None` without a title.
///
/// ```
/// use cockpit_core::draft::clean_draft;
/// let d = clean_draft("  Crash\non save ", "text", "bug", "HIGH", &["Bug".into()]).unwrap();
/// assert_eq!((d.title.as_str(), d.issue_type.as_str()), ("Crash on save", "Bug"));
/// assert!(clean_draft(" \n ", "text", "", "", &[]).is_none());
/// ```
pub fn clean_draft(
    title: &str,
    description: &str,
    issue_type: &str,
    priority: &str,
    issue_types: &[String],
) -> Option<DraftText> {
    let title = title
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if title.is_empty() {
        return None;
    }
    let description: String = description
        .replace("\r\n", "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect();
    let wanted = issue_type.trim().to_lowercase();
    let issue_type = issue_types
        .iter()
        .find(|t| t.to_lowercase() == wanted)
        .cloned()
        .unwrap_or_default();
    let priority = match priority.trim().to_lowercase().as_str() {
        "highest" => Some(Priority::Highest),
        "high" => Some(Priority::High),
        "medium" => Some(Priority::Medium),
        "low" => Some(Priority::Low),
        "lowest" => Some(Priority::Lowest),
        _ => None,
    };
    Some(DraftText {
        title: cut(&title, MAX_TITLE),
        description: cut(description.trim(), MAX_DESCRIPTION),
        issue_type,
        priority,
    })
}

fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max - 1).collect();
    out.push('…');
    out
}

/// One ticket draft, from the click to the proposal.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct TicketDraft {
    /// `draft:<kind>:<start time>`; names the container run and the reports.
    pub key: String,
    pub target: DraftTarget,
    /// The problem as the person described it.
    pub text: String,
    #[serde(default)]
    pub checkout: DraftCheckout,
    #[serde(default)]
    pub state: DraftState,
    /// Number of steps the agent has reported.
    #[serde(default)]
    pub steps: u32,
    /// The last step, for the progress line.
    #[serde(default)]
    pub progress: String,
    #[serde(default)]
    pub usage: Usage,
    /// The proposal; complete once the state is [`DraftState::Done`].
    #[serde(default)]
    pub result: Option<DraftText>,
    /// Why there is no proposal.
    #[serde(default)]
    pub ended: Option<Msg>,
}

impl TicketDraft {
    pub fn new(target: DraftTarget, text: String, checkout: DraftCheckout, at_ms: u64) -> Self {
        Self {
            key: format!("draft:{}:{at_ms}", target.kind().id()),
            target,
            text,
            checkout,
            state: DraftState::Running,
            steps: 0,
            progress: String::new(),
            usage: Usage::default(),
            result: None,
            ended: None,
        }
    }

    pub fn kind(&self) -> DraftKind {
        self.target.kind()
    }

    pub fn is_running(&self) -> bool {
        self.state == DraftState::Running
    }

    /// The proposal, once it is complete.
    pub fn proposal(&self) -> Option<&DraftText> {
        self.result
            .as_ref()
            .filter(|_| self.state == DraftState::Done)
    }

    fn fail(&mut self, reason: Msg) {
        self.state = DraftState::Failed;
        self.result = None;
        self.ended = Some(reason);
    }

    /// Takes a report of the agent in the container. `None` if it does not belong to a draft or
    /// the draft no longer runs: then nothing changes. `month_spent_cents` is what all agents
    /// spent this month, without this report.
    pub fn report(
        &mut self,
        report: AgentReport,
        limits: &AgentLimits,
        month_spent_cents: u64,
    ) -> Option<DraftEffect> {
        if !self.is_running() {
            return None;
        }
        let mut effect = DraftEffect::default();
        match report {
            AgentReport::Started { .. } => {}
            AgentReport::Step {
                title,
                text,
                input_tokens,
                output_tokens,
                millis,
            } => {
                let usage = Usage::priced(input_tokens, output_tokens, millis, &limits.pricing);
                self.usage.add(&usage);
                effect.usage = Some(usage);
                self.steps = self.steps.saturating_add(1);
                let line = if text.trim().is_empty() {
                    title
                } else {
                    format!("{title}: {text}")
                };
                self.progress = cut(&line, MAX_PROGRESS);
                // A draft is not halted and resumed: at a limit it ends.
                let month = month_spent_cents.saturating_add(usage.cost_cents);
                if let Some(reason) = limits.reached_by(&self.usage, 0, 0, month) {
                    let reason = limit_msg(reason);
                    self.fail(reason.clone());
                    effect.failed = Some(reason);
                }
            }
            AgentReport::TicketDraft {
                title,
                description,
                issue_type,
                priority,
            } => {
                self.result = Some(clean_draft(
                    &title,
                    &description,
                    &issue_type,
                    &priority,
                    self.target.issue_types(),
                )?);
            }
            AgentReport::Done { .. } => {
                if self.result.is_some() {
                    self.state = DraftState::Done;
                    effect.finished = true;
                } else {
                    let reason = msg!(CoreDraftNoProposal);
                    self.fail(reason.clone());
                    effect.failed = Some(reason);
                }
            }
            AgentReport::Failed { reason } => {
                self.fail(reason.clone());
                effect.failed = Some(reason);
            }
            AgentReport::Plan { .. }
            | AgentReport::Files { .. }
            | AgentReport::Question { .. }
            | AgentReport::HintsDelivered { .. }
            | AgentReport::ReviewComment { .. }
            | AgentReport::ReviewSummary { .. }
            | AgentReport::Repos { .. } => return None,
        }
        Some(effect)
    }
}

fn limit_msg(reason: StopReason) -> Msg {
    msg!(CoreDraftLimit, reason = reason.label_msg())
}

/// What a report has done to a draft; the workspace books and logs it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DraftEffect {
    /// New consumption for the ledger.
    pub usage: Option<Usage>,
    pub finished: bool,
    /// Why the draft ended without a proposal.
    pub failed: Option<Msg>,
}

#[cfg(test)]
mod tests;

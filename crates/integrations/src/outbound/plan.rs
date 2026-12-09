//! From an action to the call: [`plan_call`] decides which [`Outbound`] an [`Action`] becomes.
//! Pure, no network. Changes of tickets are left to the ticket modules ([`crate::tickets`]).

use cockpit_core::{Action, PrKey, Source, Workspace};

use super::{Outbound, PlanError, Targets, review_data};

/// Determines the call for an action. `before` is the state before, `after` the state after
/// a trial application (that is how we know e.g. the name of the new branch). `Ok(None)`:
/// stays local.
pub fn plan_call(
    before: &Workspace,
    after: &Workspace,
    action: &Action,
    targets: &Targets,
) -> Result<Option<Outbound>, PlanError> {
    // `(repo, head commit, number)` of a synced pull request.
    let repo_of_pr = |key: &PrKey| -> Option<(String, String, u32)> {
        before
            .sync
            .pr(key)
            .filter(|_| targets.github)
            .map(|l| (l.repo.clone(), l.head_sha.clone(), l.number))
    };
    if let Some(planned) = crate::tickets::plan(before, action, targets.tickets) {
        return planned.map(|call| call.map(Outbound::Ticket));
    }
    Ok(match action {
        // A reply on a ticket belongs to its module; here only the one on a pull request is left.
        Action::Reply { item, text } => {
            let Some(i) = before.item(item).filter(|i| before.sync.is_synced(&i.id)) else {
                return Ok(None);
            };
            let text = text.trim().to_string();
            if text.is_empty() {
                return Ok(None);
            }
            match (i.source, i.pr.as_ref()) {
                (Source::GitHub, Some(pr)) => repo_of_pr(&pr.key())
                    .map(|(repo, _, number)| Outbound::GitHubComment { repo, number, text }),
                _ => None,
            }
        }
        Action::CreateBranch { item } => {
            let Some(i) = before.item(item).filter(|i| before.sync.is_synced(&i.id)) else {
                return Ok(None);
            };
            if !(i.source == Source::Jira && targets.github) {
                return Ok(None);
            }
            // The default repo; without one the user has to set it.
            let Some(repo) = targets.default_repo.as_ref() else {
                return Err(PlanError(cockpit_i18n::msg!(IntegrationsPlanChooseRepo)));
            };
            let name = after
                .item(item)
                .and_then(|n| n.branch.clone())
                .ok_or_else(|| PlanError(cockpit_i18n::msg!(IntegrationsPlanNoBranchName)))?;
            Some(Outbound::GitHubBranch {
                repo: repo.clone(),
                name,
            })
        }
        Action::SendReview { review, comment } => {
            let (Some(r), Some((repo, sha, number))) = (before.review(review), repo_of_pr(review))
            else {
                return Ok(None);
            };
            Some(Outbound::GitHubReview {
                repo,
                number,
                review: review_data(r, comment, &sha),
            })
        }
        Action::MergePr { review, method } => {
            repo_of_pr(review).map(|(repo, sha, number)| Outbound::GitHubMerge {
                repo,
                number,
                method: *method,
                sha,
            })
        }
        Action::RestartCheck { review, check } => {
            repo_of_pr(review).map(|(repo, _, number)| Outbound::GitHubRecheck {
                repo,
                number,
                check: check.clone(),
            })
        }
        _ => None,
    })
}

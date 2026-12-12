//! Sync with Jira and GitHub: what the services report flows into the workspace.
//!
//! [`merge`] combines the state of the services ([`Remote`]) with the local workspace:
//!
//! * **New** entries are added (at the front), **removed** ones disappear.
//! * **Local state stays**: read/done, snoozes, agent runs and
//!   hints of the agent, suggestions and decisions in the review, own not yet
//!   sent line comments, verdict and „sent“.
//! * **Changed from outside** (new comments, status, checks, requested changes)
//!   appear as [`Change`].
//! * If a source fails (token expired, network gone, quota), its data stays
//!   unchanged; the state per source ([`SourceState`]) records what the cause is.
//! * A source that is switched off ([`Outcome::Off`]) loses its entries, with their local state,
//!   and its [`SourceState`].

use serde::{Deserialize, Serialize};

use crate::action::Target;
use crate::model::{Checks, Item, PrKey, Source, TicketStatus};
use crate::review::{FileDiff, LineComment, Review};
use crate::workspace::Workspace;

pub mod discovery;

mod remote;
pub use remote::*;

mod state;
pub use state::*;

mod change;
pub use change::*;

/// This many new or removed entries appear individually in the log; above that a collective line.
const MAX_SINGLE: usize = 5;
/// The state keeps this many hints per source.
const MAX_WARNINGS: usize = 5;

// ---------- Merging ----------

/// Merges the state of the services with the local workspace. Pure: `local` stays
/// unchanged, `now_ms` comes from outside.
pub fn merge(local: &Workspace, remote: &Remote, now_ms: u64) -> (Workspace, Vec<Change>) {
    let mut ws = local.clone();
    let mut changes = Vec::new();

    for data in &remote.sources {
        let source = data.source;
        let before = ws.sync.state_of(source).and_then(|s| s.problem.clone());
        match &data.outcome {
            Outcome::Failed(problem) => {
                ws.sync
                    .set_state(source, Some(problem.clone()), now_ms, &[]);
                if before.as_ref() != Some(problem) {
                    changes.push(Change::SourceProblem {
                        source,
                        problem: problem.clone(),
                    });
                }
            }
            Outcome::Loaded(loaded) => {
                merge_source(&mut ws, source, loaded, &mut changes);
                ws.sync.set_state(source, None, now_ms, &loaded.warnings);
                if before.is_some() {
                    changes.push(Change::SourceRecovered { source });
                }
            }
            Outcome::Off => drop_source(&mut ws, source, &mut changes),
        }
    }
    // Snoozes of entries that no longer exist are cleaned up.
    let items = &ws.items;
    ws.snoozed.retain(|s| items.iter().any(|i| i.id == s.item));
    (ws, changes)
}

/// Removes what a switched-off source delivered. Entries that no service delivered stay.
fn drop_source(ws: &mut Workspace, source: Source, changes: &mut Vec<Change>) {
    // A state without a stored decision about the setup counts as finished because of the data
    // that goes away here, so the decision is written down first.
    if ws.setup_finished.is_none() && ws.setup_finished() {
        ws.setup_finished = Some(true);
    }
    merge_source(ws, source, &Loaded::default(), changes);
    ws.sync.sources.retain(|s| s.source != source);
}

fn merge_source(ws: &mut Workspace, source: Source, loaded: &Loaded, changes: &mut Vec<Change>) {
    merge_items(ws, source, &loaded.items, changes);
    if source == Source::GitHub {
        merge_reviews(ws, loaded, changes);
    }
    if source == Source::GitHubProject {
        ws.sync.projects = loaded.projects.clone();
    }
}

fn merge_items(ws: &mut Workspace, source: Source, remote: &[Item], changes: &mut Vec<Change>) {
    let mut added = Vec::new();
    let mut removed = Vec::new();

    // Existing entries of this source: update or remove.
    let old = std::mem::take(&mut ws.items);
    let mut kept = Vec::with_capacity(old.len());
    for item in old {
        if item.source != source || !ws.sync.is_synced(&item.id) {
            kept.push(item);
            continue;
        }
        match remote.iter().find(|r| r.id == item.id) {
            Some(r) => kept.push(merge_item(item, r, changes)),
            None => removed.push(Change::ItemRemoved {
                id: item.id,
                key: item.key,
            }),
        }
    }
    // New entries come to the front, in the order of the service.
    let mut fresh = Vec::new();
    for r in remote {
        if !kept.iter().any(|i| i.id == r.id) && !fresh.iter().any(|i: &Item| i.id == r.id) {
            added.push(Change::ItemAdded {
                id: r.id.clone(),
                key: r.key.clone(),
                title: r.title.clone(),
            });
            fresh.push(r.clone());
        }
    }
    fresh.append(&mut kept);
    ws.items = fresh;

    // The list of entries that come from services.
    ws.sync
        .items
        .retain(|id| ws.items.iter().any(|i| &i.id == id));
    for r in remote {
        if !ws.sync.is_synced(&r.id) {
            ws.sync.items.push(r.id.clone());
        }
    }
    collapse(added, changes, |n| {
        cockpit_i18n::msg!(CoreSyncSummaryAdded, n = n)
    });
    collapse(removed, changes, |n| {
        cockpit_i18n::msg!(CoreSyncSummaryRemoved, n = n)
    });
}

/// Up to [`MAX_SINGLE`] individually, above that a collective line (the first change as carrier).
fn collapse(list: Vec<Change>, out: &mut Vec<Change>, summary: fn(usize) -> cockpit_i18n::Msg) {
    if list.len() <= MAX_SINGLE {
        out.extend(list);
        return;
    }
    out.push(Change::Summary(summary(list.len())));
}

/// The local entry `old` gets the values of the service; local state stays.
fn merge_item(old: Item, remote: &Item, changes: &mut Vec<Change>) -> Item {
    let mut item = remote.clone();

    // Local stays: read, hint of the agent, due date without counterpart in the service,
    // branch for tickets (Jira does not know it).
    item.read = old.read;
    item.agent_note = old.agent_note.clone();
    item.agent_note_msg = old.agent_note_msg.clone();
    if item.due.is_none() && remote.source == Source::GitHub {
        item.due = old.due.clone();
    }
    if item.branch.is_none() {
        item.branch = old.branch.clone();
    }
    // Priority and link to the pull request are maintained by Cockpit (Jira delivers neither):
    // what you set stays until the service itself reports a value.
    if item.priority == crate::model::Priority::default() {
        item.priority = old.priority;
    }
    if item.is_ticket() && item.pr.is_none() {
        item.pr = old.pr.clone();
    }
    // The agent's result is a local reason; it stays until the service says something new.
    if old.reason == crate::model::ReasonKind::AgentFinished && old.is_ticket() {
        item.reason = old.reason;
        item.reason_msg = old.reason_msg.clone();
        item.reason_text = old.reason_text.clone();
    }

    let mut bump = false;

    // New comments from others.
    let foreign = |list: &[crate::model::Comment]| list.iter().filter(|c| !c.own).count();
    let seen = foreign(&old.comments);
    let now_foreign: Vec<_> = remote.comments.iter().filter(|c| !c.own).collect();
    if now_foreign.len() > seen {
        for c in &now_foreign[seen..] {
            changes.push(Change::NewComment {
                id: item.id.clone(),
                key: item.key.clone(),
                author: c.author.name.clone(),
            });
        }
        bump = true;
    }

    if item.is_ticket() && item.status != old.status {
        changes.push(Change::StatusChanged {
            id: item.id.clone(),
            key: item.key.clone(),
            to: item.status,
        });
        bump = true;
    }

    if let (Some(new), Some(prev)) = (&item.pr, &old.pr) {
        if new.checks != prev.checks {
            changes.push(Change::ChecksChanged {
                id: item.id.clone(),
                number: new.key(),
                to: new.checks,
            });
            bump = true;
        }
        if new.changes_requested && !prev.changes_requested {
            changes.push(Change::ChangesRequested {
                id: item.id.clone(),
                number: new.key(),
            });
            bump = true;
        }
    }
    if item.reason != old.reason && item.reason != crate::model::ReasonKind::Comment {
        bump = true;
    }
    if bump {
        item.read = false;
    }
    item
}

fn merge_reviews(ws: &mut Workspace, loaded: &Loaded, changes: &mut Vec<Change>) {
    let old = std::mem::take(&mut ws.reviews);
    let mut kept = Vec::with_capacity(old.len());
    let mut by_number: Vec<Review> = Vec::new();
    for review in old {
        if ws.sync.pr(review.key()).is_some() {
            by_number.push(review);
        } else {
            kept.push(review);
        }
    }
    // Reviews that no longer exist on GitHub disappear (only linked ones).
    let mut merged: Vec<Review> = Vec::new();
    for r in &loaded.reviews {
        let previous = by_number.iter().position(|o| o.key().same(&r.key()));
        let mut review = match previous {
            Some(i) => merge_review(by_number.remove(i), r, changes),
            None => {
                // Number already taken locally (for example by sample data): the service wins.
                kept.retain(|k| !k.key().same(&r.key()));
                r.clone()
            }
        };
        // A PR can drop out of a bounded sync and later return. Its qualified key on the
        // locally linked ticket preserves the relationship even while the review is absent.
        if review.ticket_key.is_none() && !review.repo.is_empty() {
            let key = review.key();
            let mut linked = ws.items.iter().filter(|item| {
                item.is_ticket() && item.pr.as_ref().is_some_and(|pr| pr.key() == key)
            });
            if let Some(ticket) = linked.next()
                && linked.next().is_none()
            {
                review.ticket_key = Some(ticket.key.clone());
            }
        }
        merged.push(review);
    }
    // New reviews to the front, existing ones in their place: simply before the rest.
    merged.append(&mut kept);
    ws.reviews = merged;

    ws.sync.prs = loaded.prs.clone();
}

/// The local review `old` gets diff, title and checks of the service.
fn merge_review(old: Review, remote: &Review, changes: &mut Vec<Change>) -> Review {
    let mut review = remote.clone();
    review.agent_reviewed = old.agent_reviewed;
    review.suggestions = old.suggestions.clone();
    review.verdict = old.verdict;
    review.sent = old.sent;
    review.merged = old.merged;
    if review.ticket_key.is_none() {
        review.ticket_key = old.ticket_key.clone();
    }
    review.line_comments = carry_drafts(&old, &review.files, changes);
    review
}

/// Transfer own drafts into the new diff. The position is an index into the lines
/// of the file; if the diff changes, we look for the same line again (kind, number, text).
fn carry_drafts(
    old: &Review,
    new_files: &[FileDiff],
    changes: &mut Vec<Change>,
) -> Vec<LineComment> {
    let mut out = Vec::new();
    for draft in &old.line_comments {
        if old.files == new_files {
            out.push(draft.clone());
            continue;
        }
        let old_lines = old
            .files
            .iter()
            .find(|f| f.name == draft.file)
            .map(|f| f.lines.as_slice());
        let line = old_lines.and_then(|l| l.get(draft.line));
        // The same line (kind and text; the number shifts) – with several equal ones
        // the equally-numbered one.
        let moved = line.and_then(|l| {
            let same = |x: &&crate::review::DiffLine| x.kind == l.kind && x.text == l.text;
            let nth = old_lines?[..draft.line].iter().filter(same).count();
            new_files
                .iter()
                .find(|f| f.name == draft.file)?
                .lines
                .iter()
                .enumerate()
                .filter(|(_, x)| same(x))
                .nth(nth)
                .map(|(i, _)| i)
        });
        match moved {
            Some(index) => out.push(LineComment {
                line: index,
                ..draft.clone()
            }),
            None => changes.push(Change::DraftDropped {
                number: old.key(),
                place: match line {
                    Some(l) => format!("{}, Zeile {}", draft.file, l.no),
                    None => draft.file.clone(),
                },
                text: draft.text.clone(),
            }),
        }
    }
    out
}

#[cfg(test)]
mod tests;

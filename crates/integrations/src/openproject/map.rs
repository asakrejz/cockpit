//! OpenProject responses → types from `cockpit-core`. Pure functions, without network.

use cockpit_core::{
    Comment, ME_MARK, OpenProjectRef, Person, Priority, ReasonKind, Scope, Source, Sprint,
    SprintState, TicketStatus,
};
use cockpit_core::{Item, Kind};
use cockpit_i18n::msg;

use super::dto::{Activity, Project, Status, Version, WorkPackage};
use crate::{text, time};

/// What the mapping looks things up in: the lists OpenProject keeps apart from the work packages.
pub struct Lookups<'a> {
    /// The ID of the key holder (`GET /api/v3/users/me`).
    pub me: u64,
    pub statuses: &'a [Status],
    pub projects: &'a [Project],
    pub versions: &'a [Version],
    /// The day, as seconds since 1970 (UTC): decides whether an open version has begun.
    pub today_s: i64,
    /// The address people open in the browser, without a trailing slash.
    pub site: &'a str,
}

/// The visible key of a work package. Like a Jira key it holds a hyphen, so a pull request that
/// names it (`OP-123`) links to it.
pub fn item_key(id: u64) -> String {
    format!("OP-{id}")
}

/// The number of the work package a key names (`OP-123` → 123); the inverse of [`item_key`].
pub fn work_package_id(key: &str) -> Option<u64> {
    key.strip_prefix("OP-")
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok())
}

/// **The one rule** that maps a status of OpenProject onto the status of a ticket. OpenProject
/// has no status categories, only the flag `isClosed`: a closed status is `Done`, whatever it is
/// called. The open ones are told apart by their name: waiting for a review or a test is
/// `Review`, work that has begun is `InProgress`, everything else (new, specified, confirmed,
/// scheduled, on hold) is `Open`.
pub fn status_of(name: &str, is_closed: bool) -> TicketStatus {
    let name = name.trim().to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if is_closed {
        TicketStatus::Done
    } else if has(&["review", "testing", "developed"]) {
        TicketStatus::Review
    } else if has(&["progress", "develop", "doing", "started", "implement"]) {
        TicketStatus::InProgress
    } else {
        TicketStatus::Open
    }
}

/// The priority from its name in OpenProject (`Low`, `Normal`, `High`, `Immediate` are the
/// defaults; common other names too). Unknown names count as medium.
pub fn priority_of(name: &str) -> Priority {
    match name.trim().to_lowercase().as_str() {
        "immediate" | "urgent" | "critical" | "blocker" | "highest" => Priority::Highest,
        "high" | "major" => Priority::High,
        "low" | "minor" => Priority::Low,
        "lowest" | "trivial" => Priority::Lowest,
        _ => Priority::Medium,
    }
}

/// A day (`2026-12-01`) as seconds since 1970 (UTC).
fn day_s(day: &str) -> Option<i64> {
    time::parse_iso(&format!("{}T00:00:00Z", day.trim()))
}

/// **The one rule** that maps a version onto the state of a sprint: a closed version is
/// `Closed`; an open or locked one (still being worked on) is `Future` while its start date lies
/// ahead and `Active` otherwise, also when it has no dates.
pub fn version_to_sprint(v: &Version, today_s: i64) -> Sprint {
    let start = v.start_date.as_deref().unwrap_or_default();
    let state = if v.status.trim().eq_ignore_ascii_case("closed") {
        SprintState::Closed
    } else if day_s(start).is_some_and(|s| s > today_s) {
        SprintState::Future
    } else {
        SprintState::Active
    };
    Sprint {
        id: v.id.to_string(),
        name: v.name.clone(),
        state,
        start: start.to_string(),
        end: v.end_date.clone().unwrap_or_default(),
    }
}

/// A work package as an inbox entry. Assigned to me → `Scope::Mine`, reason `Assigned`; every
/// other one is the team's, shown because it is in a project that is read. Comments are empty,
/// they come through [`comments_to_core`]; the link needs the site and is set by the caller.
pub fn work_package_to_item(wp: &WorkPackage, look: &Lookups<'_>) -> Item {
    let l = &wp.links;
    let mine = l.assignee.id() == Some(look.me);
    let owner = match l.assignee.title() {
        _ if mine => Person::me(),
        Some(name) => text::person(name),
        None => Person::nobody(),
    };
    let (reason, reason_msg, scope) = if mine {
        (ReasonKind::Assigned, msg!(ReasonAssigned), Scope::Mine)
    } else {
        (ReasonKind::Comment, msg!(ReasonInProject), Scope::Team)
    };
    let status = l
        .status
        .id()
        .and_then(|id| look.statuses.iter().find(|s| s.id == id));
    let native_status =
        status.map_or_else(|| l.status.title().unwrap_or_default(), |s| s.name.as_str());
    let key = item_key(wp.id);
    Item {
        id: text::id_from(&[&key]),
        kind: Kind::Ticket,
        source: Source::OpenProject,
        title: wp.subject.clone(),
        description: wp
            .description
            .as_ref()
            .and_then(|d| d.raw.clone())
            .unwrap_or_default(),
        description_rich: None,
        reason,
        reason_msg: Some(reason_msg),
        reason_text: String::new(),
        time: String::new(),
        scope,
        owner,
        status: status_of(native_status, status.is_some_and(|s| s.is_closed)),
        priority: l.priority.title().map(priority_of).unwrap_or_default(),
        branch: None,
        pr: None,
        agent_note: None,
        agent_note_msg: None,
        comments: Vec::new(),
        read: false,
        due: wp.due_date.clone().filter(|d| !d.is_empty()),
        repo: None,
        labels: Vec::new(),
        sprint: l
            .version
            .id()
            .and_then(|id| look.versions.iter().find(|v| v.id == id))
            .map(|v| version_to_sprint(v, look.today_s)),
        issue_type: l.kind.title().map(str::to_string),
        reporter: l.author.title().map(|name| {
            if l.author.id() == Some(look.me) {
                ME_MARK.to_string()
            } else {
                name.to_string()
            }
        }),
        watching: false,
        team: None,
        updated_ms: time::parse_iso(&wp.updated_at).map(|s| s.max(0) as u64 * 1000),
        url: Some(format!("{}/work_packages/{}", look.site, wp.id)),
        details: (!native_status.is_empty()).then(|| cockpit_core::Details {
            fields: vec![cockpit_core::DetailField {
                id: "status".into(),
                name: String::new(),
                value: cockpit_core::DetailValue::Text(native_status.into()),
            }],
            attachments: Vec::new(),
        }),
        project: None,
        co_assignees: Vec::new(),
        milestone: None,
        open_project: l.project.id().map(|id| {
            let known = look.projects.iter().find(|p| p.id == id);
            OpenProjectRef {
                id: known
                    .map(|p| p.identifier.clone())
                    .filter(|i| !i.is_empty())
                    .unwrap_or_else(|| id.to_string()),
                name: known
                    .map(|p| p.name.clone())
                    .or_else(|| l.project.title().map(str::to_string))
                    .unwrap_or_default(),
            }
        }),
        key,
    }
}

/// The comments of a work package, oldest first as OpenProject lists them. Entries that only
/// record a change carry no text and are left out.
pub fn comments_to_core(activities: &[Activity], me: u64) -> Vec<Comment> {
    activities
        .iter()
        .filter_map(|a| {
            let raw = a.comment.as_ref()?.raw.as_deref()?.trim();
            if raw.is_empty() {
                return None;
            }
            let own = a.links.user.id() == Some(me);
            let name = a.links.user.title().unwrap_or_default();
            Some(Comment {
                author: if own {
                    Person::me()
                } else {
                    text::person(name)
                },
                time: String::new(),
                created_ms: time::parse_iso(&a.created_at).map(|s| s.max(0) as u64 * 1000),
                text: raw.to_string(),
                text_msg: None,
                rich: None,
                own,
            })
        })
        .collect()
}

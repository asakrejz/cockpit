//! The inbox filters: one list says which filters exist, what they are called, which choices
//! they offer and what they start with. The values live in [`InboxFilter`], which reads and
//! writes them by filter ID (`get`/`set`), always as text where the empty text means „all“, and
//! decides which entries match.

mod inbox;

pub use inbox::InboxFilter;

/// Which tickets count by their sprint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SprintView {
    /// Tickets of the active sprint.
    #[default]
    Current,
    /// No restriction by sprint.
    AllOpen,
    /// Tickets updated in the last [`RECENT_DAYS`] days.
    Recent,
    /// Tickets without a sprint.
    Backlog,
    /// The planning view: the open Jira tickets of one project, grouped by sprint like Jira's
    /// backlog (see [`crate::sprints::plan_sections`]). Pull requests drop out.
    Plan,
}

impl SprintView {
    /// The IDs, in display order.
    pub const IDS: &'static [&'static str] = &["current", "open", "recent", "backlog", "plan"];

    pub fn id(self) -> &'static str {
        match self {
            SprintView::Current => "current",
            SprintView::AllOpen => "open",
            SprintView::Recent => "recent",
            SprintView::Backlog => "backlog",
            SprintView::Plan => "plan",
        }
    }

    pub fn from_id(id: &str) -> Option<SprintView> {
        [
            SprintView::Current,
            SprintView::AllOpen,
            SprintView::Recent,
            SprintView::Backlog,
            SprintView::Plan,
        ]
        .into_iter()
        .find(|v| v.id() == id)
    }
}

/// "Recently updated" means this many days.
pub const RECENT_DAYS: u64 = 14;

/// The value of the project filter for pull requests without a ticket key.
pub const NO_TICKET: &str = "-";

/// The value of the person filter for „assigned to me“.
pub const ASSIGNED_TO_ME: &str = "@me";

/// The value of the person filter for tickets nobody is assigned to.
pub const UNASSIGNED: &str = "@none";

/// The ID the chip of the chosen Jira project carries (it is no inbox filter, but a setting of
/// the workspace).
pub const JIRA_PROJECT_FILTER: &str = "jira_project";

/// A filter that is not at its start value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveFilter {
    /// Filter ID, or [`JIRA_PROJECT_FILTER`].
    pub id: &'static str,
    /// The chosen value as the person reads it.
    pub value: String,
}

/// Which entries a filter acts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Applies {
    Both,
    Tickets,
    PullRequests,
}

/// Where the choices of a filter come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choices {
    /// The IDs, in display order.
    Fixed(&'static [&'static str]),
    /// From the entries in the workspace (see `Workspace::filter_choices`).
    FromData,
}

/// One filter of the inbox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilterDef {
    /// Stable ID: key for `InboxFilter::get`/`set`.
    pub id: &'static str,
    /// The filter has the choice „no restriction“ (its value is the empty text).
    pub has_all: bool,
    pub choices: Choices,
    /// Value at the start (the empty text = „all“).
    pub default: &'static str,
    pub applies: Applies,
}

const DONE_IDS: &[&str] = &["on", "off"];

const WATCHED_IDS: &[&str] = &["off", "on"];

/// All inbox filters, in display order.
pub const FILTERS: &[FilterDef] = &[
    FilterDef {
        id: "source",
        has_all: false,
        choices: Choices::Fixed(crate::SourceFilter::IDS),
        default: "all",
        applies: Applies::Both,
    },
    FilterDef {
        id: "sprint",
        has_all: false,
        choices: Choices::Fixed(SprintView::IDS),
        default: "current",
        applies: Applies::Tickets,
    },
    FilterDef {
        id: "project",
        has_all: true,
        choices: Choices::FromData,
        default: "",
        applies: Applies::Both,
    },
    FilterDef {
        id: "repo",
        has_all: true,
        choices: Choices::FromData,
        default: "",
        applies: Applies::PullRequests,
    },
    FilterDef {
        id: "person",
        has_all: true,
        choices: Choices::FromData,
        default: "",
        applies: Applies::Both,
    },
    FilterDef {
        id: "reporter",
        has_all: true,
        choices: Choices::FromData,
        default: "",
        applies: Applies::Tickets,
    },
    FilterDef {
        id: "watched",
        has_all: false,
        choices: Choices::Fixed(WATCHED_IDS),
        default: "off",
        applies: Applies::Tickets,
    },
    FilterDef {
        id: "status",
        has_all: true,
        choices: Choices::Fixed(crate::TicketStatus::IDS),
        default: "",
        applies: Applies::Both,
    },
    FilterDef {
        id: "type",
        has_all: true,
        choices: Choices::FromData,
        default: "",
        applies: Applies::Tickets,
    },
    FilterDef {
        id: "priority",
        has_all: true,
        choices: Choices::Fixed(crate::Priority::IDS),
        default: "",
        applies: Applies::Tickets,
    },
    FilterDef {
        id: "label",
        has_all: true,
        choices: Choices::FromData,
        default: "",
        applies: Applies::Both,
    },
    FilterDef {
        id: "done",
        has_all: false,
        choices: Choices::Fixed(DONE_IDS),
        default: "on",
        applies: Applies::Tickets,
    },
];

/// The definition of a filter by ID.
pub fn filter_def(id: &str) -> Option<&'static FilterDef> {
    FILTERS.iter().find(|f| f.id == id)
}

#[cfg(test)]
mod tests;

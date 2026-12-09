//! What the provider of a ticket can do, as plain data. [`Capabilities::of`] is the one place
//! that maps a [`Source`] to features: whoever offers or accepts a feature asks here instead of
//! comparing sources.
//!
//! The answer is about the provider, not about one ticket. What also depends on the ticket stays
//! with the caller: labels and closing need an issue (not a draft item), converting needs a draft
//! item.

use crate::TicketProvider;
use crate::model::{Item, Source};

/// Whose list of people a ticket can be assigned to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssigneesOf {
    /// The people of the Jira project in the ticket key.
    Project,
    /// The people of the issue's repository.
    Repository,
}

/// How a provider plans tickets in time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IterationKind {
    /// Sprints of the project's boards: a ticket moves between them and the backlog, which is
    /// what the planning view does.
    Sprint,
    /// An iteration field of a project, set like the other project fields. A project may have
    /// none.
    ProjectField,
    /// The versions of a project (OpenProject): a ticket has at most one, and the project lists
    /// them with a status and dates. A ticket moves between them and out of them (the backlog)
    /// like between sprints.
    Version,
}

/// What a new ticket of a provider is made of, beyond title and description.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Creation {
    /// The person picks one of the issue types of the project.
    pub issue_types: bool,
    /// A project can require further fields.
    pub required_fields: bool,
    /// The issue is created in a repository the person names, not in the project itself.
    pub repository: bool,
    /// The ticket can start in a status or column of the person's choice.
    pub initial_status: bool,
}

/// The features of a ticket provider. [`Capabilities::NONE`] is a source that is not one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    /// Write a comment on a ticket.
    pub comment: bool,
    pub change_status: bool,
    /// `None` = a ticket cannot be assigned.
    pub assign: Option<AssigneesOf>,
    pub set_priority: bool,
    pub iteration: Option<IterationKind>,
    /// Add and remove labels (showing them needs no capability).
    pub edit_labels: bool,
    pub close_reopen: bool,
    /// Edit title and description.
    pub edit_text: bool,
    /// `None` = no new tickets.
    pub create: Option<Creation>,
    /// Tickets that exist only in a project (draft items) and can be converted into issues.
    pub draft_items: bool,
    /// Further fields a project defines, each with a value to set.
    pub project_fields: bool,
    pub attachments: bool,
    /// Descriptions and comments are Markdown.
    pub markdown: bool,
}

impl Capabilities {
    pub const NONE: Capabilities = Capabilities {
        comment: false,
        change_status: false,
        assign: None,
        set_priority: false,
        iteration: None,
        edit_labels: false,
        close_reopen: false,
        edit_text: false,
        create: None,
        draft_items: false,
        project_fields: false,
        attachments: false,
        markdown: false,
    };

    /// The features of the ticket provider behind `source`. GitHub pull requests are not a ticket
    /// provider: replying to one or merging it belongs to the review, not to these features.
    pub const fn of(source: Source) -> Capabilities {
        match source {
            Source::Jira => Capabilities {
                comment: true,
                change_status: true,
                assign: Some(AssigneesOf::Project),
                set_priority: true,
                iteration: Some(IterationKind::Sprint),
                edit_labels: false,
                close_reopen: false,
                edit_text: true,
                create: Some(Creation {
                    issue_types: true,
                    required_fields: true,
                    repository: false,
                    initial_status: false,
                }),
                draft_items: false,
                project_fields: false,
                attachments: true,
                markdown: false,
            },
            Source::GitHubProject => Capabilities {
                comment: true,
                change_status: true,
                assign: Some(AssigneesOf::Repository),
                set_priority: true,
                iteration: Some(IterationKind::ProjectField),
                edit_labels: true,
                close_reopen: true,
                edit_text: true,
                create: Some(Creation {
                    issue_types: false,
                    required_fields: false,
                    repository: true,
                    initial_status: true,
                }),
                draft_items: true,
                project_fields: true,
                attachments: false,
                markdown: true,
            },
            Source::OpenProject => Capabilities {
                comment: true,
                change_status: true,
                assign: Some(AssigneesOf::Project),
                set_priority: true,
                iteration: Some(IterationKind::Version),
                edit_labels: false,
                close_reopen: false,
                edit_text: true,
                create: Some(Creation {
                    issue_types: true,
                    required_fields: true,
                    repository: false,
                    initial_status: false,
                }),
                draft_items: false,
                project_fields: false,
                attachments: false,
                markdown: true,
            },
            Source::GitHub => Capabilities::NONE,
        }
    }

    /// Can a ticket move between sprints or versions and the backlog (iteration row, moves of
    /// the planning view)?
    pub fn moves_between_sprints(&self) -> bool {
        matches!(
            self.iteration,
            Some(IterationKind::Sprint | IterationKind::Version)
        )
    }
}

impl TicketProvider {
    /// What this provider can do, the same as [`Capabilities::of`] its source.
    pub const fn capabilities(self) -> Capabilities {
        match self {
            TicketProvider::Jira => Capabilities::of(Source::Jira),
            TicketProvider::GitHubProjects => Capabilities::of(Source::GitHubProject),
            TicketProvider::OpenProject => Capabilities::of(Source::OpenProject),
        }
    }
}

impl Item {
    /// The features of the provider this entry comes from.
    pub fn capabilities(&self) -> Capabilities {
        Capabilities::of(self.source)
    }
}

#[cfg(test)]
mod tests;

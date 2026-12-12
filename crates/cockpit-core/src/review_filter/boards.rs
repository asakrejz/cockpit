//! Board scopes for the Reviews list: workspaces may use Jira, GitHub Projects or OpenProject.

use super::*;
use crate::{Item, Source};

fn scope_id(provider: TicketProvider, id: &str) -> String {
    match provider {
        TicketProvider::GitHubProjects => id.to_string(),
        _ => format!("{}:{id}", provider.id()),
    }
}

fn provider_of(item: &Item) -> Option<TicketProvider> {
    match item.source {
        Source::GitHub => None,
        Source::GitHubProject => Some(TicketProvider::GitHubProjects),
        Source::Jira => Some(TicketProvider::Jira),
        Source::OpenProject => Some(TicketProvider::OpenProject),
    }
}

impl Workspace {
    /// The current board: the ticket list's selected project, then Jira's chosen board,
    /// then the single known project. Several projects without a selection mean no single board.
    pub fn current_review_board(&self, provider: TicketProvider) -> Option<(String, String)> {
        let projects = self.review_board_labels(provider);
        let selected = self.inbox_filter.project.as_deref();
        let jira = (provider == TicketProvider::Jira)
            .then_some(self.jira_project.as_deref())
            .flatten();
        [selected, jira]
            .into_iter()
            .flatten()
            .find_map(|selected| projects.iter().find(|(id, _)| id == selected).cloned())
            .or_else(|| (projects.len() == 1).then(|| projects[0].clone()))
    }

    pub(super) fn current_board_reviews(&self, provider: TicketProvider) -> Vec<PrKey> {
        let board = self.current_review_board(provider).map(|(id, _)| id);
        self.reviews_linked_to(|item| {
            provider_of(item) == Some(provider)
                && item
                    .board_id()
                    .is_some_and(|id| board.as_deref().is_none_or(|board| board == id))
        })
    }

    /// The reviews linked to tickets in any of the chosen projects.
    pub fn project_reviews(&self, ids: &[String]) -> Vec<PrKey> {
        self.reviews_linked_to(|item| {
            provider_of(item)
                .zip(item.board_id())
                .is_some_and(|(provider, id)| ids.contains(&scope_id(provider, id)))
        })
    }

    fn reviews_linked_to(&self, included: impl Fn(&Item) -> bool) -> Vec<PrKey> {
        let mut out = Vec::new();
        for item in self
            .items
            .iter()
            .filter(|item| item.is_ticket() && included(item))
        {
            for review in self.linked_reviews(&item.id) {
                let key = review.key();
                if !out.iter().any(|k: &PrKey| k.same(&key)) {
                    out.push(key);
                }
            }
        }
        out
    }

    fn review_board_labels(&self, provider: TicketProvider) -> Vec<(String, String)> {
        let mut projects = if provider == TicketProvider::Jira {
            let mut ids: Vec<_> = self
                .items
                .iter()
                .filter(|item| item.source == Source::Jira)
                .filter_map(Item::board_id)
                .map(str::to_string)
                .chain(self.jira_project.clone())
                .collect();
            ids.sort();
            ids.dedup();
            ids.into_iter().map(|id| (id.clone(), id)).collect()
        } else {
            self.known_ticket_projects(provider)
        };
        for (id, label) in &mut projects {
            if label.is_empty() {
                *label = self
                    .sync
                    .project(id)
                    .map_or_else(|| id.clone(), |project| project.reference().to_string());
            }
        }
        projects
    }

    /// Known projects of the current ticket provider, with the number of linked reviews.
    pub fn review_projects(&self, provider: TicketProvider) -> Vec<ProjectChoice> {
        let mut out: Vec<_> = self
            .review_board_labels(provider)
            .into_iter()
            .map(|(id, title)| {
                let id = scope_id(provider, &id);
                let count = self.project_reviews(std::slice::from_ref(&id)).len();
                ProjectChoice { id, title, count }
            })
            .collect();
        out.sort_by_key(|project| project.title.to_lowercase());
        out
    }
}

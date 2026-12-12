//! What the dialog for a new ticket starts with, from what the workspace already knows: the
//! projects, the project to preselect and the columns a ticket can start in. The lists of the
//! provider itself (`/api/tickets/projects`) are merged in by the caller.

use crate::TicketProvider;
use crate::model::TicketStatus;
use crate::project::{DEFAULT_COLUMNS, option_for};
use crate::workspace::Workspace;

/// How a project is named in a choice: Jira's key comes before the name (`BAU · Baukasten`);
/// a GitHub project is known by an opaque node ID, so only its title shows.
pub fn ticket_project_label(provider: TicketProvider, key: &str, name: &str) -> String {
    match provider {
        _ if name.is_empty() => key.to_string(),
        TicketProvider::Jira => format!("{key} · {name}"),
        TicketProvider::GitHubProjects => name.to_string(),
        TicketProvider::OpenProject => name.to_string(),
    }
}

impl Workspace {
    /// The projects of `provider` the workspace knows without asking it, as `(id, name)` sorted by
    /// name: Jira's are the keys of the tickets already here (and the chosen project), GitHub
    /// Projects' the projects the sync read.
    pub fn known_ticket_projects(&self, provider: TicketProvider) -> Vec<(String, String)> {
        let mut list: Vec<(String, String)> = match provider {
            TicketProvider::Jira => self
                .projects()
                .into_iter()
                .map(|k| (k.clone(), k))
                .collect(),
            TicketProvider::GitHubProjects => self
                .sync
                .projects
                .iter()
                .map(|m| (m.id.clone(), m.title.clone()))
                .collect(),
            TicketProvider::OpenProject => self.open_projects(),
        };
        list.sort_by_key(|(_, name)| name.to_lowercase());
        list
    }

    /// The project a new ticket of `provider` starts in, before the person chooses: Jira's
    /// planning project; `None` where the first of the list is as good as any.
    pub fn default_ticket_project(&self, provider: TicketProvider) -> Option<String> {
        match provider {
            TicketProvider::Jira => self.plan_project(provider),
            TicketProvider::GitHubProjects | TicketProvider::OpenProject => None,
        }
    }

    /// The statuses a new ticket can start in for the project `project_id`: those of the four
    /// default columns the project has a column for, in board order. Empty for a project the
    /// sync has not read.
    pub fn project_start_statuses(&self, project_id: &str) -> Vec<TicketStatus> {
        let options = self
            .sync
            .project(project_id)
            .and_then(|m| m.status_def().map(|d| d.options.as_slice()))
            .unwrap_or_default();
        DEFAULT_COLUMNS
            .iter()
            .map(|(_, status)| *status)
            .filter(|status| option_for(options, *status).is_some())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo;

    #[test]
    fn jira_projects_come_from_the_tickets_and_the_chosen_project() {
        let mut w = demo::workspace();
        w.jira_project = Some("ZED".into());
        let list = w.known_ticket_projects(TicketProvider::Jira);
        assert!(list.iter().any(|(id, name)| id == "ZED" && name == "ZED"));
        let mut sorted = list.clone();
        sorted.sort_by_key(|(_, name)| name.to_lowercase());
        assert_eq!(list, sorted);
        assert_eq!(
            w.default_ticket_project(TicketProvider::Jira),
            Some("ZED".into())
        );
    }

    #[test]
    fn a_project_is_named_as_its_provider_knows_it() {
        let label = ticket_project_label;
        assert_eq!(
            label(TicketProvider::Jira, "BAU", "Baukasten"),
            "BAU · Baukasten"
        );
        assert_eq!(label(TicketProvider::Jira, "BAU", ""), "BAU");
        assert_eq!(
            label(TicketProvider::GitHubProjects, "PVT_1", "Roadmap"),
            "Roadmap"
        );
        assert_eq!(label(TicketProvider::GitHubProjects, "PVT_1", ""), "PVT_1");
    }

    #[test]
    fn a_project_without_sync_data_offers_no_start_status() {
        let w = Workspace::default();
        assert!(w.project_start_statuses("PVT_none").is_empty());
        assert!(
            w.known_ticket_projects(TicketProvider::GitHubProjects)
                .is_empty()
        );
        assert_eq!(
            w.default_ticket_project(TicketProvider::GitHubProjects),
            None
        );
    }
}

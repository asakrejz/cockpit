//! The Agile API of Jira Software: the open sprints of a project's boards. Read only.

use cockpit_core::{Sprint, SprintState};
use cockpit_i18n::msg;

use super::super::dto::{AgileSprint, BoardPage, SprintPage};
use super::JiraClient;
use crate::Error;

/// At most this many boards of one project are asked for their sprints.
pub const MAX_BOARDS: usize = 10;
/// At most this many open sprints come from one board.
const SPRINTS_PAGE: usize = 50;

impl JiraClient {
    /// The active and planned sprints of the boards of `project`, as Jira lists them per board
    /// (`GET /rest/agile/1.0/board?projectKeyOrId=…`, then `GET …/board/{id}/sprint`). A board
    /// without sprints (Kanban) or one the key may not see is skipped; any other failure is
    /// the caller's to handle. Doubles across boards stay: [`cockpit_core::sprints::sprint_choices`]
    /// merges them.
    pub async fn open_sprints(&self, project: &str) -> Result<Vec<Sprint>, Error> {
        if !cockpit_core::is_project_key(project) {
            return Err(Error::Coded(msg!(
                IntegrationsJiraBadProjectKey,
                project = project
            )));
        }
        let boards: BoardPage = self
            .read_json(self.get("/rest/agile/1.0/board").query(&[
                ("projectKeyOrId", project.to_string()),
                ("maxResults", MAX_BOARDS.to_string()),
            ]))
            .await?;
        let mut out = Vec::new();
        for board in boards.values.iter().take(MAX_BOARDS) {
            let page: Result<SprintPage, Error> = self
                .read_json(
                    self.get(&format!("/rest/agile/1.0/board/{}/sprint", board.id))
                        .query(&[
                            ("state", "active,future".to_string()),
                            ("maxResults", SPRINTS_PAGE.to_string()),
                        ]),
                )
                .await;
            match page {
                Ok(page) => out.extend(page.values.iter().filter_map(sprint_from)),
                Err(Error::Rejected(_) | Error::NotFound | Error::NoPermission) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(out)
    }
}

/// A sprint of the Agile API for the app; an unknown state leaves it out.
fn sprint_from(s: &AgileSprint) -> Option<Sprint> {
    Some(Sprint {
        id: s.id.to_string(),
        name: s.name.trim().to_string(),
        state: SprintState::parse(&s.state)?,
        start: s.start_date.clone().unwrap_or_default(),
        end: s.end_date.clone().unwrap_or_default(),
    })
}

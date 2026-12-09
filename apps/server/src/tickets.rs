//! The lookups behind the dialogs for a new ticket and the pickers of a ticket
//! (`/api/tickets/…`), all answered by the module of the active ticket provider, and the flow
//! that creates a ticket (`create.rs`). Without an active provider every lookup answers
//! `active: false`.

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Query, State};
use axum::response::{IntoResponse, Response};
use cockpit_core::TicketProvider;
use cockpit_core::api::{
    AssignableResponse, IssueTypesResponse, IterationsResponse, RequiredFieldsResponse,
    TicketProjectsResponse,
};
use cockpit_i18n::msg;
use cockpit_integrations::tickets::AssignScope;
use cockpit_integrations::{Error, TicketService};

use crate::app::{AppState, action_error};
use crate::sync::ActionFailure;

mod create;

type Query_ = Query<HashMap<String, String>>;

/// `GET /api/tickets/projects`: the projects a ticket can go into.
pub(crate) async fn projects(State(state): State<AppState>) -> Response {
    answer(state.ticket_projects().await)
}

/// `GET /api/tickets/issue-types?project=…`: the issue types a new ticket of the project can
/// have.
pub(crate) async fn issue_types(State(state): State<AppState>, Query(q): Query_) -> Response {
    answer(state.ticket_issue_types(param(&q, "project")).await)
}

/// `GET /api/tickets/create-fields?project=…&issue_type=…`: what a new ticket of the project and
/// issue type requires beyond the texts.
pub(crate) async fn create_fields(State(state): State<AppState>, Query(q): Query_) -> Response {
    answer(
        state
            .ticket_required_fields(param(&q, "project"), param(&q, "issue_type"))
            .await,
    )
}

/// `GET /api/tickets/iterations?project=…`: where a ticket of the project can be planned into.
pub(crate) async fn iterations(State(state): State<AppState>, Query(q): Query_) -> Response {
    answer(state.ticket_iterations(param(&q, "project")).await)
}

/// `GET /api/tickets/assignable?project=…&repo=…&query=…`: people a ticket can be assigned to.
/// The provider takes the project or the repository, whichever it asks people by.
pub(crate) async fn assignable(State(state): State<AppState>, Query(q): Query_) -> Response {
    answer(
        state
            .ticket_assignable(param(&q, "project"), param(&q, "repo"), param(&q, "query"))
            .await,
    )
}

fn param<'a>(q: &'a HashMap<String, String>, name: &str) -> &'a str {
    q.get(name).map(String::as_str).unwrap_or_default()
}

fn answer<T: serde::Serialize>(result: Result<T, ActionFailure>) -> Response {
    match result {
        Ok(answer) => Json(answer).into_response(),
        Err(e) => action_error(e),
    }
}

/// What a lookup was asking for, so a failure can say it.
#[derive(Clone, Copy)]
enum Lookup {
    Projects,
    People,
    Other(&'static str),
}

/// How a failed lookup of the provider reaches the person: a message of this program (a bad
/// key) is a refusal of the request, anything else the service's.
fn lookup_failed(tickets: &TicketService, what: Lookup, e: Error) -> ActionFailure {
    let provider = tickets.provider();
    let service = tickets.service();
    tracing::warn!(
        "{service} {}: {e}",
        match what {
            Lookup::Projects => "projects",
            Lookup::People => "assignable people",
            Lookup::Other(name) => name,
        }
    );
    let message = match (provider, what) {
        (TicketProvider::Jira, Lookup::Projects) => {
            msg!(ServerRunJiraNoProjects, error = e.msg())
        }
        (TicketProvider::Jira, Lookup::People) => msg!(ServerRunJiraNoPeople, error = e.msg()),
        (TicketProvider::GitHubProjects, Lookup::People) => {
            msg!(ServerRunGithubNoPeople, error = e.msg())
        }
        _ => msg!(
            ServerRunServiceFailed,
            service = service.to_string(),
            error = e.msg()
        ),
    };
    match e {
        Error::Coded(m) => ActionFailure::Plan(m),
        _ => ActionFailure::Service(message),
    }
}

impl AppState {
    /// The active ticket provider with the state of the workspace, or `None` without one.
    async fn ticket_lookup(
        &self,
    ) -> Option<(cockpit_integrations::Services, cockpit_core::Workspace)> {
        let services = self.services().await;
        services.tickets.as_ref()?;
        Some((services, self.inner.live.copy()))
    }

    pub async fn ticket_projects(&self) -> Result<TicketProjectsResponse, ActionFailure> {
        let Some((services, known)) = self.ticket_lookup().await else {
            return Ok(TicketProjectsResponse::default());
        };
        let tickets = active(&services)?;
        let projects = tickets
            .projects(&known)
            .await
            .map_err(|e| lookup_failed(tickets, Lookup::Projects, e))?;
        Ok(TicketProjectsResponse {
            active: true,
            projects,
        })
    }

    pub async fn ticket_issue_types(
        &self,
        project: &str,
    ) -> Result<IssueTypesResponse, ActionFailure> {
        let Some((services, _)) = self.ticket_lookup().await else {
            return Ok(IssueTypesResponse::default());
        };
        let tickets = active(&services)?;
        let types = tickets
            .issue_types(project)
            .await
            .map_err(|e| lookup_failed(tickets, Lookup::Other("issue types"), e))?;
        Ok(IssueTypesResponse {
            active: true,
            types,
        })
    }

    pub async fn ticket_required_fields(
        &self,
        project: &str,
        issue_type: &str,
    ) -> Result<RequiredFieldsResponse, ActionFailure> {
        let Some((services, _)) = self.ticket_lookup().await else {
            return Ok(RequiredFieldsResponse::default());
        };
        let tickets = active(&services)?;
        let fields = tickets
            .required_fields(project, issue_type)
            .await
            .map_err(|e| lookup_failed(tickets, Lookup::Other("required fields"), e))?;
        Ok(RequiredFieldsResponse {
            active: true,
            fields,
        })
    }

    pub async fn ticket_iterations(
        &self,
        project: &str,
    ) -> Result<IterationsResponse, ActionFailure> {
        let Some((services, known)) = self.ticket_lookup().await else {
            return Ok(IterationsResponse::default());
        };
        let tickets = active(&services)?;
        let found = tickets
            .iterations(project, &known)
            .await
            .map_err(|e| lookup_failed(tickets, Lookup::Other("iterations"), e))?;
        Ok(IterationsResponse {
            active: true,
            iterations: found.sprints,
            complete: found.complete,
        })
    }

    pub async fn ticket_assignable(
        &self,
        project: &str,
        repo: &str,
        query: &str,
    ) -> Result<AssignableResponse, ActionFailure> {
        let Some((services, _)) = self.ticket_lookup().await else {
            return Ok(AssignableResponse::default());
        };
        let tickets = active(&services)?;
        let people = tickets
            .assignable(&AssignScope { project, repo }, query)
            .await
            .map_err(|e| lookup_failed(tickets, Lookup::People, e))?;
        Ok(AssignableResponse {
            active: true,
            people,
        })
    }
}

/// The active provider of `services`; `ticket_lookup` has checked that there is one.
fn active(services: &cockpit_integrations::Services) -> Result<&TicketService, ActionFailure> {
    services.tickets.as_ref().ok_or(ActionFailure::Internal)
}

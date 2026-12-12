use super::*;

impl AppState {
    /// Builds the services that are set up **and** have a key. Blocking
    /// (.env file).
    pub(crate) fn services_build(&self) -> Services {
        let sources = self.sources();
        let mut services = Services::default();
        let g = sources.github_config();
        // The sign-in via OAuth goes before the token.
        if let Some((t, app)) = self.github_credentials() {
            match GitHubClient::new(&g.api_url, t) {
                Ok(client) => {
                    services.github = Some(GitHubService {
                        client: client.with_limits(sources.pr_limits).with_app(app),
                        repos: g.repos.clone(),
                    })
                }
                Err(e) => tracing::warn!("GitHub: {e}"),
            }
        }
        // Only the chosen ticket provider is built.
        services.tickets = match sources.ticket_provider {
            TicketProvider::Jira => self.jira_service(&sources).map(TicketService::Jira),
            TicketProvider::GitHubProjects => self
                .projects_service(&sources)
                .map(TicketService::GitHubProjects),
            TicketProvider::OpenProject => self
                .openproject_service(&sources)
                .map(TicketService::OpenProject),
        };
        services
    }

    /// GitHub Projects, if projects are chosen and GitHub has a credential. Blocking.
    fn projects_service(&self, sources: &Sources) -> Option<ProjectsService> {
        let p = sources
            .github_projects
            .as_ref()
            .filter(|p| !p.projects.is_empty())?;
        let (t, app) = self.github_credentials()?;
        match GitHubClient::new(&sources.github_config().api_url, t) {
            Ok(client) => Some(ProjectsService {
                client: client.with_app(app),
                projects: p.projects.clone(),
                status_field: p.status_field.clone(),
                status_overrides: sources.ticket_status_maps.github_projects.clone(),
                team_field: p.team_field.clone(),
            }),
            Err(e) => {
                tracing::warn!("GitHub Projects: {e}");
                None
            }
        }
    }

    /// OpenProject, if its address is configured and its API key is in the .env file. Blocking.
    fn openproject_service(&self, sources: &Sources) -> Option<OpenProjectService> {
        let o = sources.openproject.as_ref()?;
        let key = self.token(secrets::OPENPROJECT)?;
        match OpenProjectClient::new(&o.url, key) {
            Ok(client) => Some(OpenProjectService {
                client: client
                    .with_status_overrides(sources.ticket_status_maps.openproject.clone()),
                projects: o.projects.clone(),
            }),
            Err(e) => {
                tracing::warn!("OpenProject: {e}");
                None
            }
        }
    }

    /// Jira with its query, if it is set up and the access is there. Blocking.
    fn jira_service(&self, sources: &Sources) -> Option<JiraService> {
        let j = sources.jira.as_ref()?;
        let client = self.jira_client()?;
        // A project chosen in the app takes precedence over `projects` and `jql` of the file.
        let live = self.inner.live.copy();
        let query = jql_for_selection(
            &j.projects,
            j.jql.as_deref(),
            live.jira_project.as_deref(),
            live.inbox_filter.sprint,
        );
        match (client, query) {
            (Ok(client), Ok(query)) => Some(JiraService {
                client: client
                    .with_team_field(j.team_field.as_deref())
                    .with_status_overrides(sources.ticket_status_maps.jira.clone()),
                jql: query.jql,
                in_project: query.in_selection,
                fields: cockpit_integrations::jira::FieldPrefs {
                    hidden: j.hidden_fields.clone(),
                    order: j.field_order.clone(),
                },
            }),
            (Err(e), _) | (_, Err(e)) => {
                tracing::warn!("Jira: {e}");
                None
            }
        }
    }

    /// The Jira client: via OAuth (through the Atlassian gateway), otherwise with email and API token.
    /// `None` if Jira is not set up or the access is missing. Blocking.
    pub(crate) fn jira_client(&self) -> Option<Result<JiraClient, cockpit_integrations::Error>> {
        let sources = self.sources();
        let token = sources
            .jira
            .as_ref()
            .filter(|j| !j.site.is_empty())
            .and_then(|j| self.token(secrets::JIRA).map(|t| (j, t)));
        let kind = AuthChoice::pick(
            sources.jira_auth,
            token.is_some(),
            self.oauth_state(Service::Atlassian),
        );
        match kind {
            AuthKind::OAuth => self.jira_oauth_client(),
            AuthKind::Token => token.map(|(j, t)| JiraClient::new(&j.site, &j.email, t)),
            AuthKind::None => None,
        }
    }

    /// The access to GitHub and whether it is the sign-in via the app. The picked method decides
    /// ([`cockpit_core::AuthChoice::pick`], the same rule as
    /// [`cockpit_core::ServiceStatus::resolve`]); without a choice a working sign-in goes before
    /// the token. Blocking.
    pub(crate) fn github_credentials(&self) -> Option<(cockpit_integrations::Secret, bool)> {
        let token = self.token(secrets::GITHUB);
        let kind = AuthChoice::pick(
            self.sources().github_auth,
            token.is_some(),
            self.oauth_state(Service::GitHub),
        );
        match kind {
            AuthKind::OAuth => self.oauth_tokens(Service::GitHub).map(|t| (t.access, true)),
            AuthKind::Token => token.map(|t| (t, false)),
            AuthKind::None => None,
        }
    }

    /// The access to GitHub (see [`Self::github_credentials`]). Blocking.
    pub(crate) fn github_access(&self) -> Option<cockpit_integrations::Secret> {
        self.github_credentials().map(|(t, _)| t)
    }

    /// A key from the .env file, empty counts as missing. Blocking.
    pub(crate) fn token(&self, name: &str) -> Option<cockpit_integrations::Secret> {
        match self.inner.secrets.get(name) {
            Ok(t) => t.filter(|t| !t.is_empty()),
            Err(e) => {
                tracing::warn!("Key \"{name}\" not readable: {e}");
                None
            }
        }
    }
}

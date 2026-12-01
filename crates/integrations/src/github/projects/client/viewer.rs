//! The projects of the signed-in user and their organizations, asked for in the widest way the
//! credential allows.

use cockpit_core::Right;
use serde_json::{Value, json};

use super::super::dto::{Conn, OrgNode, Viewer, ViewerData};
use super::super::queries;
use crate::Error;
use crate::github::client::GitHubClient;

/// Organizations per call when asking for their projects.
const ORG_CHUNK: usize = 20;

impl GitHubClient {
    /// The user, their projects and the organizations with theirs.
    ///
    /// One query asks for everything. GitHub fails all of it when one part is refused, though:
    /// a fine-grained token cannot read the projects of a user account, and may not be allowed
    /// into one of several organizations. Then each part is asked for alone and what is refused is
    /// left out, so that the projects the credential can read still show. Only when nothing at
    /// all can be read is the refusal an error ([`Error::MissingRight`]).
    pub(super) async fn viewer_with_projects(&self) -> Result<Viewer, Error> {
        match self
            .graphql(
                &queries::list_viewer(),
                json!({}),
                Right::ProjectsRead,
                true,
            )
            .await
        {
            Err(Error::MissingRight {
                right: Right::ProjectsRead,
                ..
            }) => self.viewer_by_parts().await,
            other => viewer_of(other?),
        }
    }

    async fn viewer_by_parts(&self) -> Result<Viewer, Error> {
        let (data, orgs_denied) = self.part(&queries::viewer_orgs(), json!({})).await?;
        let mut viewer = viewer_of(data)?;
        let (data, user_denied) = self.part(&queries::viewer_projects(), json!({})).await?;
        let user = viewer_of(data)?;
        if viewer.login.is_empty() {
            viewer.login = user.login;
        }
        viewer.projects_v2 = user.projects_v2;
        let logins: Vec<String> = viewer
            .organizations
            .iter()
            .flat_map(|c| c.items())
            .map(|o| o.login.clone())
            .filter(|l| !l.is_empty())
            .collect();
        let mut orgs: Vec<OrgNode> = Vec::new();
        let mut any_org_denied = false;
        for chunk in logins.chunks(ORG_CHUNK) {
            let mut vars = serde_json::Map::new();
            for (i, login) in chunk.iter().enumerate() {
                vars.insert(format!("l{i}"), json!(login));
            }
            let (data, denied) = self
                .part(&queries::org_projects(chunk.len()), Value::Object(vars))
                .await?;
            any_org_denied |= denied;
            for (i, login) in chunk.iter().enumerate() {
                let node = data.get(format!("o{i}")).filter(|v| !v.is_null());
                orgs.push(match node {
                    Some(n) => serde_json::from_value(n.clone())
                        .map_err(|e| Error::Response(e.to_string()))?,
                    None => OrgNode {
                        login: login.clone(),
                        projects_v2: None,
                    },
                });
            }
        }
        let readable = viewer
            .projects_v2
            .as_ref()
            .is_some_and(|c| c.items().count() > 0)
            || orgs.iter().any(|o| o.projects_v2.is_some());
        if !readable && (orgs_denied || user_denied || any_org_denied) {
            return Err(Error::MissingRight {
                right: Right::ProjectsRead,
                kind: self.access().kind,
            });
        }
        viewer.organizations = Some(Conn {
            nodes: orgs.into_iter().map(Some).collect(),
        });
        Ok(viewer)
    }

    /// One part of the list: what was refused is left out and reported by the flag.
    async fn part(&self, query: &str, variables: Value) -> Result<(Value, bool), Error> {
        self.graphql_partial(query, variables, Right::ProjectsRead, true, true)
            .await
    }
}

/// The viewer of an answer; a refused part leaves `data` or `viewer` `null`, which is no viewer.
fn viewer_of(data: Value) -> Result<Viewer, Error> {
    if data.is_null() {
        return Ok(Viewer::default());
    }
    Ok(serde_json::from_value::<ViewerData>(data)
        .map_err(|e| Error::Response(e.to_string()))?
        .viewer
        .unwrap_or_default())
}

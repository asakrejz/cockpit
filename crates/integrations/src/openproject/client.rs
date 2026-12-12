//! Client for OpenProject (API v3): the connection, the read calls, and the writes of the
//! ticket module (`write.rs`, `create.rs`).

use cockpit_core::status_mapping::{ProjectStatusOverrides, StatusOverrides, for_project};
use serde::de::DeserializeOwned;

use super::dto::{Activity, Collection, Project, Status, User, Version, WorkPackage};
use crate::http::{base_url, client, send};
use crate::{Error, Secret};

/// The most work packages one fetch loads. The newest changes come first.
pub const MAX_WORK_PACKAGES: usize = 200;

/// Elements per request; OpenProject allows up to 1000 by default.
const PAGE_SIZE: usize = 100;

/// Most pages of a list that is not a work package list (projects, versions, statuses).
const MAX_PAGES: usize = 20;

mod create;
mod write;

pub struct OpenProjectClient {
    http: reqwest::Client,
    /// The address of the instance without a trailing slash, as people open it in the browser.
    site: String,
    key: Secret,
    status_overrides: ProjectStatusOverrides,
}

impl std::fmt::Debug for OpenProjectClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenProjectClient")
            .field("site", &self.site)
            .field("key", &self.key)
            .finish()
    }
}

/// The work packages of one fetch.
#[derive(Debug, Default)]
pub struct WorkPackagePage {
    pub items: Vec<WorkPackage>,
    /// There were more than the limit.
    pub truncated: bool,
}

impl OpenProjectClient {
    /// `url` is the address of the instance (`https://openproject.example.com`); the API key is
    /// sent as the password of the user `apikey`.
    pub fn new(url: &str, key: Secret) -> Result<Self, Error> {
        Ok(Self {
            http: client()?,
            site: base_url(url)?,
            key,
            status_overrides: Default::default(),
        })
    }

    pub fn with_status_overrides(mut self, status_overrides: ProjectStatusOverrides) -> Self {
        self.status_overrides = status_overrides;
        self
    }

    pub(crate) fn status_overrides(&self, project: &str) -> &StatusOverrides {
        for_project(&self.status_overrides, project)
    }

    /// The address people open in the browser.
    pub fn site(&self) -> &str {
        &self.site
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, format!("{}/api/v3{path}", self.site))
            .basic_auth("apikey", Some(self.key.expose()))
            .header("Accept", "application/json")
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        self.request(reqwest::Method::GET, path)
    }

    async fn read_json<T: DeserializeOwned>(
        &self,
        req: reqwest::RequestBuilder,
    ) -> Result<T, Error> {
        let text = send(req)
            .await
            .map_err(|e| e.without_key(self.key.expose()))?;
        serde_json::from_str(&text).map_err(|e| Error::Response(e.to_string()))
    }

    /// The elements of a collection, page by page, at most `max`. `filters` is OpenProject's
    /// JSON list of filters, `sort` its list of sort criteria; both optional. The second value
    /// says that more elements existed.
    async fn collect<T: DeserializeOwned>(
        &self,
        path: &str,
        filters: Option<&str>,
        sort: Option<&str>,
        max: usize,
    ) -> Result<(Vec<T>, bool), Error> {
        let mut out: Vec<T> = Vec::new();
        for page in 1..=MAX_PAGES.max(max.div_ceil(PAGE_SIZE)) {
            let mut req = self.get(path).query(&[
                ("pageSize", PAGE_SIZE.to_string()),
                ("offset", page.to_string()),
            ]);
            if let Some(f) = filters {
                req = req.query(&[("filters", f)]);
            }
            if let Some(s) = sort {
                req = req.query(&[("sortBy", s)]);
            }
            let got: Collection<T> = self.read_json(req).await?;
            let (total, count) = (got.total as usize, got.count);
            out.extend(got.into_elements());
            if out.len() >= max {
                let more = out.len() > max || out.len() < total;
                out.truncate(max);
                return Ok((out, more));
            }
            if count == 0 || out.len() >= total {
                break;
            }
        }
        Ok((out, false))
    }

    /// The user the key belongs to. Read only (`GET /api/v3/users/me`).
    pub async fn me(&self) -> Result<User, Error> {
        self.read_json(self.get("/users/me")).await
    }

    /// The name of the key holder (empty if OpenProject names none). Read only.
    pub async fn my_name(&self) -> Result<String, Error> {
        Ok(self.me().await?.name.unwrap_or_default())
    }

    /// Every status, with the flag that says it closes a work package.
    pub async fn statuses(&self) -> Result<Vec<Status>, Error> {
        Ok(self.collect("/statuses", None, None, 1000).await?.0)
    }

    /// The projects the key can see.
    pub async fn projects(&self) -> Result<Vec<Project>, Error> {
        Ok(self.collect("/projects", None, None, 1000).await?.0)
    }

    /// Every version the key can see.
    pub async fn versions(&self) -> Result<Vec<Version>, Error> {
        Ok(self.collect("/versions", None, None, 1000).await?.0)
    }

    /// The versions of one project (`identifier` is its short name or its number).
    pub async fn project_versions(&self, identifier: &str) -> Result<Vec<Version>, Error> {
        let path = format!("/projects/{}/versions", path_part(identifier)?);
        Ok(self.collect(&path, None, None, 1000).await?.0)
    }

    /// The open work packages of one project (its sub-projects included, as OpenProject
    /// answers) or, without one, of every project the key can see; the most recently changed
    /// first, at most [`MAX_WORK_PACKAGES`].
    pub async fn work_packages(&self, project: Option<&str>) -> Result<WorkPackagePage, Error> {
        let path = match project {
            Some(p) => format!("/projects/{}/work_packages", path_part(p)?),
            None => "/work_packages".to_string(),
        };
        let (items, truncated) = self
            .collect(
                &path,
                Some(r#"[{"status":{"operator":"o","values":null}}]"#),
                Some(r#"[["updatedAt","desc"]]"#),
                MAX_WORK_PACKAGES,
            )
            .await?;
        Ok(WorkPackagePage { items, truncated })
    }

    /// The history of a work package, oldest first; the comments are among it.
    pub async fn activities(&self, id: u64) -> Result<Vec<Activity>, Error> {
        Ok(self
            .collect(&format!("/work_packages/{id}/activities"), None, None, 1000)
            .await?
            .0)
    }
}

/// A project as it goes into an address: its short name (letters, digits, `-`, `_`) or its
/// number. Anything else is refused before it can change the path.
fn path_part(project: &str) -> Result<&str, Error> {
    if cockpit_core::is_project_id(project)
        || (!project.is_empty() && project.bytes().all(|b| b.is_ascii_digit()))
    {
        Ok(project)
    } else {
        Err(Error::Config(format!(
            "\"{project}\" is not an OpenProject project identifier"
        )))
    }
}

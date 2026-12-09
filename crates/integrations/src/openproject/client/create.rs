//! A new work package: the types a project offers, the fields it requires for a type (both
//! read only: a form validates and persists nothing), the people it can be assigned to, and the
//! call that creates it (`POST /api/v3/projects/{id}/work_packages`, right to add work
//! packages).

use cockpit_core::api::{IssueType, RequiredField};
use cockpit_core::{CreatedOpenProjectTicket, OpenProjectRef, Person, RequiredFieldValue};
use cockpit_i18n::msg;
use serde_json::json;

use super::write::Failed;
use super::{OpenProjectClient, path_part};
use crate::openproject::dto::{WorkPackage, WorkPackageType};
use crate::openproject::map::item_key;
use crate::openproject::requests::{create_body, extras_valid};
use crate::openproject::schema::Form;
use crate::{Error, text};

/// Most people one lookup of assignable people returns.
const MAX_PEOPLE: usize = 30;

impl OpenProjectClient {
    /// The types a new work package of `project` can have, in OpenProject's order, each name
    /// once. Read only.
    pub async fn types(&self, project: &str) -> Result<Vec<IssueType>, Error> {
        let path = format!("/projects/{}/types", path_part(project)?);
        let list: Vec<WorkPackageType> = self.collect(&path, None, None, 1000).await?.0;
        let mut out: Vec<IssueType> = Vec::new();
        for t in list {
            if !out.iter().any(|o| o.name.eq_ignore_ascii_case(&t.name)) {
                out.push(IssueType {
                    id: t.id.to_string(),
                    name: t.name,
                });
            }
        }
        Ok(out)
    }

    /// The fields a new work package of `project` with the type `type_id` needs beyond subject
    /// and description, from the form of the project. Read only.
    pub async fn create_fields(
        &self,
        project: &str,
        type_id: &str,
    ) -> Result<Vec<RequiredField>, Error> {
        let path = format!("/projects/{}/work_packages/form", path_part(project)?);
        if type_id.is_empty() || !type_id.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::Coded(msg!(
                IntegrationsOpenprojectBadType,
                id = type_id
            )));
        }
        let body = json!({ "_links": { "type": { "href": format!("/api/v3/types/{type_id}") } } });
        let form: Form = self
            .read_json(self.request(reqwest::Method::POST, &path).json(&body))
            .await?;
        Ok(form.required_fields())
    }

    /// People and groups whose name contains `query` that work packages of `project` can be
    /// assigned to, the key's holder as [`Person::me`]. Read only.
    pub async fn assignable_people(
        &self,
        project: &str,
        query: &str,
    ) -> Result<Vec<Person>, Error> {
        let me = format!("/api/v3/users/{}", self.me().await?.id);
        let query = query.trim().to_lowercase();
        Ok(self
            .available_assignees(project)
            .await?
            .into_iter()
            .filter(|p| p.name.to_lowercase().contains(&query))
            .take(MAX_PEOPLE)
            .map(|p| {
                if p.href() == me {
                    Person::me()
                } else {
                    text::person(&p.name)
                }
            })
            .collect())
    }

    /// Creates a work package in `project` of the type called `type_name` and returns what
    /// Cockpit books. `extra` holds the further fields the project requires
    /// ([`OpenProjectClient::create_fields`]); one that is still missing is OpenProject's to
    /// name in its refusal.
    pub async fn create_work_package(
        &self,
        project: &str,
        type_name: &str,
        subject: &str,
        description: &str,
        extra: &[RequiredFieldValue],
    ) -> Result<CreatedOpenProjectTicket, Error> {
        let project = project.trim();
        let path = format!("/projects/{}/work_packages", path_part(project)?);
        if !extras_valid(extra) {
            return Err(Error::Coded(msg!(IntegrationsOpenprojectCreateBadFields)));
        }
        let types = self.types(project).await?;
        let kind = types
            .iter()
            .find(|t| t.name.trim().eq_ignore_ascii_case(type_name.trim()))
            .and_then(|t| t.id.parse::<u64>().ok())
            .ok_or_else(|| {
                Error::Coded(msg!(
                    IntegrationsOpenprojectNoType,
                    name = type_name.trim(),
                    project = project
                ))
            })?;
        let body = create_body(subject.trim(), description, kind, extra);
        let answer = self
            .exchange(self.request(reqwest::Method::POST, &path).json(&body))
            .await
            .map_err(Failed::into_error)?;
        let made: WorkPackage =
            serde_json::from_str(&answer).map_err(|e| Error::Response(e.to_string()))?;
        let key = item_key(made.id);
        Ok(CreatedOpenProjectTicket {
            id: text::id_from(&[&key]),
            url: format!("{}/work_packages/{}", self.site, made.id),
            project: OpenProjectRef {
                id: project.to_string(),
                name: made.links.project.title().unwrap_or_default().to_string(),
            },
            key,
        })
    }
}

//! The fields a project requires for a new ticket of an issue type
//! (`GET /rest/api/3/issue/createmeta/{project}/issuetypes/{type}`). Read only.

use cockpit_core::api::{RequiredField, RequiredFieldKind, RequiredFieldOption};
use cockpit_core::new_ticket::{OWN_FIELDS, is_extra_field_id, is_issue_type_id};
use cockpit_i18n::msg;
use serde::Deserialize;

use super::JiraClient;
use super::create::bad_key;
use crate::Error;

/// This many fields per page and at most in total.
const PAGE: usize = 50;
const MAX_FIELDS: usize = 500;

#[derive(Debug, Deserialize)]
struct Page {
    #[serde(default, alias = "values")]
    fields: Vec<FieldDto>,
    #[serde(default)]
    total: Option<usize>,
    #[serde(default, rename = "isLast")]
    is_last: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FieldDto {
    #[serde(default)]
    field_id: String,
    #[serde(default)]
    key: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    required: bool,
    #[serde(default)]
    has_default_value: bool,
    #[serde(default)]
    schema: Schema,
    #[serde(default)]
    allowed_values: Vec<ValueDto>,
}

#[derive(Debug, Default, Deserialize)]
struct Schema {
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    system: Option<String>,
    /// `com.atlassian.jira.plugin.system.customfieldtypes:textarea` and the like.
    #[serde(default)]
    custom: Option<String>,
}

/// An allowed value: select lists name it `value`, priorities and versions `name`.
#[derive(Debug, Deserialize)]
struct ValueDto {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    value: Option<String>,
}

fn options(values: Vec<ValueDto>) -> Vec<RequiredFieldOption> {
    values
        .into_iter()
        .filter_map(|v| {
            let id = v.id.filter(|id| !id.is_empty())?;
            let name = v.name.or(v.value).unwrap_or_else(|| id.clone());
            Some(RequiredFieldOption { id, name })
        })
        .collect()
}

fn kind(schema: &Schema, values: Vec<ValueDto>) -> RequiredFieldKind {
    // The part after the colon names a custom field type.
    let custom = schema
        .custom
        .as_deref()
        .map(|c| c.rsplit(':').next().unwrap_or(c));
    let unsupported = || RequiredFieldKind::Unsupported(custom.unwrap_or(&schema.kind).to_string());
    match schema.kind.as_str() {
        "string" if values.is_empty() => {
            // Jira takes these as rich-text documents, not as plain strings.
            if custom == Some("textarea") || schema.system.as_deref() == Some("environment") {
                RequiredFieldKind::Paragraph
            } else {
                RequiredFieldKind::Text
            }
        }
        "number" => RequiredFieldKind::Number,
        "option" | "priority" | "version" | "securitylevel" => {
            let options = options(values);
            if options.is_empty() {
                unsupported()
            } else {
                RequiredFieldKind::Choice(options)
            }
        }
        _ => unsupported(),
    }
}

/// The field if the user has to fill it in: required, without a default and not one of the
/// fields every new ticket carries anyway.
fn to_fill_in(dto: FieldDto) -> Option<RequiredField> {
    let id = if dto.field_id.is_empty() {
        dto.key
    } else {
        dto.field_id
    };
    if !dto.required || dto.has_default_value || OWN_FIELDS.contains(&id.as_str()) {
        return None;
    }
    let kind = if is_extra_field_id(&id) {
        kind(&dto.schema, dto.allowed_values)
    } else {
        RequiredFieldKind::Unsupported(dto.schema.kind)
    };
    let name = if dto.name.is_empty() {
        id.clone()
    } else {
        dto.name
    };
    Some(RequiredField { id, name, kind })
}

impl JiraClient {
    /// The fields a new ticket of `project` with the issue type `issue_type` (its ID) needs
    /// beyond project, issue type, summary and description, in Jira's order, over all pages.
    /// Fields with a default value and the reporter are left out. Read only.
    pub async fn create_fields(
        &self,
        project: &str,
        issue_type: &str,
    ) -> Result<Vec<RequiredField>, Error> {
        if !cockpit_core::is_project_key(project) {
            return Err(bad_key(project));
        }
        if !is_issue_type_id(issue_type) {
            return Err(Error::Coded(msg!(
                IntegrationsJiraCreateBadIssueType,
                id = issue_type
            )));
        }
        let path = format!("/rest/api/3/issue/createmeta/{project}/issuetypes/{issue_type}");
        let mut out = Vec::new();
        let mut start = 0;
        loop {
            let query = [("startAt", start), ("maxResults", PAGE)];
            let page: Page = self.read_json(self.get(&path).query(&query)).await?;
            let got = page.fields.len();
            start += got;
            out.extend(page.fields.into_iter().filter_map(to_fill_in));
            let last = page
                .is_last
                .unwrap_or_else(|| page.total.is_none_or(|total| start >= total));
            if last || got == 0 || start >= MAX_FIELDS {
                return Ok(out);
            }
        }
    }
}

//! What OpenProject's forms say and the rules that choose among it. Pure: the client asks the
//! form (`POST …/form` validates and persists nothing), these functions read the answer.

use cockpit_core::api::{RequiredField, RequiredFieldKind, RequiredFieldOption};
use cockpit_core::{Priority, TicketStatus};
use serde::Deserialize;
use serde_json::{Map, Value};

use super::dto::{Principal, Status, id_of};
use super::map::{priority_of, status_of};
use crate::outbound::NoAccount;

/// One value an attribute of a form allows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowed {
    /// The address that names the value in a link (`/api/v3/statuses/7`).
    pub href: String,
    pub name: String,
}

impl Allowed {
    pub fn id(&self) -> Option<u64> {
        id_of(&self.href)
    }
}

/// The answer of a work package form, as far as Cockpit reads it.
#[derive(Debug, Default, Deserialize)]
pub struct Form {
    #[serde(rename = "_embedded", default)]
    embedded: Embedded,
}

#[derive(Debug, Default, Deserialize)]
struct Embedded {
    /// The attributes by name, each with its type, flags and allowed values.
    #[serde(default)]
    schema: Map<String, Value>,
    /// What the form would send: the values given plus the defaults OpenProject fills in.
    #[serde(default)]
    payload: Value,
}

/// The values an attribute allows, as OpenProject lists them. A form embeds the resources
/// (`_embedded.allowedValues`) or only links them with their titles (`_links.allowedValues`);
/// both are read, the embedded ones first.
fn allowed_values(attribute: &Value) -> Vec<Allowed> {
    let text = |v: &Value, keys: &[&str]| {
        keys.iter()
            .find_map(|k| v[*k].as_str())
            .unwrap_or_default()
            .to_string()
    };
    let embedded: Vec<Allowed> = attribute["_embedded"]["allowedValues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            Some(Allowed {
                href: v["_links"]["self"]["href"].as_str()?.to_string(),
                name: text(v, &["name", "value"]),
            })
        })
        .filter(|a| is_api_href(&a.href))
        .collect();
    if !embedded.is_empty() {
        return embedded;
    }
    attribute["_links"]["allowedValues"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            Some(Allowed {
                href: v["href"].as_str()?.to_string(),
                name: text(v, &["title"]),
            })
        })
        .filter(|a| is_api_href(&a.href))
        .collect()
}

/// Is this the name of a custom field (`customField12`)? The only extra attributes a new work
/// package takes from Cockpit: the standard ones are set by the texts and pickers of the dialog.
pub fn is_custom_field(id: &str) -> bool {
    id.strip_prefix("customField")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Attributes every new work package carries on its own.
const OWN_ATTRIBUTES: [&str; 4] = ["subject", "description", "type", "project"];

impl Form {
    /// The values the attribute `name` allows, in OpenProject's order.
    pub fn allowed(&self, name: &str) -> Vec<Allowed> {
        self.embedded
            .schema
            .get(name)
            .map(allowed_values)
            .unwrap_or_default()
    }

    /// Has the form already a value for `name` (a default OpenProject fills in)?
    fn has_value(&self, name: &str) -> bool {
        let payload = &self.embedded.payload;
        !payload[name].is_null() || !payload["_links"][name]["href"].is_null()
    }

    /// The fields the person has to fill in for a new work package: required and writable, not
    /// one of the attributes the dialog has anyway, without a default. A type of attribute
    /// Cockpit cannot fill in is named, which blocks creating until it is dealt with in
    /// OpenProject.
    pub fn required_fields(&self) -> Vec<RequiredField> {
        let mut out: Vec<RequiredField> = self
            .embedded
            .schema
            .iter()
            .filter(|(name, attribute)| {
                !name.starts_with('_')
                    && !OWN_ATTRIBUTES.contains(&name.as_str())
                    && attribute["required"].as_bool() == Some(true)
                    && attribute["writable"].as_bool() != Some(false)
                    && !self.has_value(name)
            })
            .map(|(name, attribute)| RequiredField {
                id: name.clone(),
                name: attribute["name"].as_str().unwrap_or(name).to_string(),
                kind: kind(name, attribute),
            })
            .collect();
        out.sort_by(|a, b| (a.id.len(), &a.id).cmp(&(b.id.len(), &b.id)));
        out
    }
}

fn kind(name: &str, attribute: &Value) -> RequiredFieldKind {
    let type_name = attribute["type"].as_str().unwrap_or_default();
    let unsupported = || RequiredFieldKind::Unsupported(type_name.to_string());
    if !is_custom_field(name) {
        return unsupported();
    }
    match type_name {
        "String" => RequiredFieldKind::Text,
        "Formattable" => RequiredFieldKind::Paragraph,
        "Integer" | "Float" => RequiredFieldKind::Number,
        "CustomOption" => {
            let options: Vec<RequiredFieldOption> = allowed_values(attribute)
                .into_iter()
                .map(|a| RequiredFieldOption {
                    id: a.href,
                    name: a.name,
                })
                .collect();
            if options.is_empty() {
                unsupported()
            } else {
                RequiredFieldKind::Choice(options)
            }
        }
        _ => unsupported(),
    }
}

/// May this address be sent as the value of a choice? Only an address of the API itself.
pub fn is_api_href(href: &str) -> bool {
    href.strip_prefix("/api/v3/").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-'))
    })
}

/// **The one rule** that chooses the status a change leads to: the first of the statuses the
/// work package may go to (the form's allowed values, in OpenProject's order) that
/// [`status_of`] maps onto `target`. `statuses` is the list of all statuses; it says which one is
/// closed, since the form's links carry only a title.
pub fn choose_status<'a>(
    allowed: &'a [Allowed],
    statuses: &[Status],
    target: TicketStatus,
    rules: &cockpit_core::status_mapping::StatusOverrides,
) -> Option<&'a Allowed> {
    allowed.iter().find(|a| {
        let known = statuses.iter().find(|s| Some(s.id) == a.id());
        let (name, closed) =
            known.map_or((a.name.as_str(), false), |s| (s.name.as_str(), s.is_closed));
        rules.accepts(name, target, status_of(name, closed))
    })
}

/// The priority among those allowed that means `target`: the first in OpenProject's order whose
/// name maps to it ([`priority_of`]). A name `priority_of` does not know counts as medium, so
/// for medium a known name (`Normal`, `Medium`) comes before such a name.
pub fn choose_priority(allowed: &[Allowed], target: Priority) -> Option<&Allowed> {
    let means = |a: &&Allowed| priority_of(&a.name) == target;
    let known = |a: &&Allowed| {
        priority_of(&a.name) != Priority::Medium
            || ["normal", "medium"]
                .iter()
                .any(|n| a.name.trim().eq_ignore_ascii_case(n))
    };
    allowed
        .iter()
        .filter(means)
        .find(known)
        .or_else(|| allowed.iter().find(means))
}

/// The one person (or group) whose name is exactly `name` (spaces at the ends do not count).
/// No one or several: none, Cockpit does not guess.
pub fn choose_principal<'a>(
    people: &'a [Principal],
    name: &str,
) -> Result<&'a Principal, NoAccount> {
    let name = name.trim();
    let mut hits = people.iter().filter(|p| p.name.trim() == name);
    match (hits.next(), hits.next()) {
        (Some(p), None) => Ok(p),
        (None, _) => Err(NoAccount::None),
        (Some(_), Some(_)) => Err(NoAccount::Several),
    }
}

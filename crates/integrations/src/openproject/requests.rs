//! The bodies of OpenProject's write calls as plain data. The client sends them; nothing here
//! touches the network.

use cockpit_core::new_ticket::fields_valid;
use cockpit_core::{RequiredFieldInput, RequiredFieldValue};
use serde_json::{Map, Value, json};

use super::schema::{is_api_href, is_custom_field};

/// A change that sets the link `name` (`status`, `assignee`, …) to `href`, or empties it.
pub fn link_change(name: &str, href: Option<&str>) -> Value {
    json!({ "_links": { name: { "href": href } } })
}

/// A change of the version link; `None` takes the work package out of every version.
pub fn version_change(version: Option<u64>) -> Value {
    let href = version.map(|v| format!("/api/v3/versions/{v}"));
    link_change("version", href.as_deref())
}

/// A change of title and description, only those given. The description goes out as Markdown;
/// an empty one empties the field.
pub fn fields_change(subject: Option<&str>, description: Option<&str>) -> Value {
    let mut change = Map::new();
    if let Some(s) = subject {
        change.insert("subject".into(), json!(s));
    }
    if let Some(d) = description {
        change.insert("description".into(), json!({ "raw": d }));
    }
    Value::Object(change)
}

/// The body of an update: the change and the version of the content it was made against, so
/// that OpenProject refuses it (409) when somebody else changed the work package meanwhile.
pub fn with_lock(mut change: Value, lock_version: u64) -> Value {
    change["lockVersion"] = json!(lock_version);
    change
}

/// The body of a comment (`POST /api/v3/work_packages/{id}/activities`).
pub fn comment_body(text: &str) -> Value {
    json!({ "comment": { "raw": text } })
}

/// Are these fields of a new work package ones Cockpit may send: filled in, named once, custom
/// fields only, and a choice only an address of the API?
pub fn extras_valid(extra: &[RequiredFieldValue]) -> bool {
    fields_valid(extra)
        && extra.iter().all(|f| {
            is_custom_field(&f.id)
                && match &f.value {
                    RequiredFieldInput::Option(href) => is_api_href(href.trim()),
                    _ => true,
                }
        })
}

/// A number as typed, as JSON; one that does not parse becomes `null`.
fn number(n: &str) -> Value {
    let n = n.trim();
    n.parse::<i64>()
        .map(Value::from)
        .unwrap_or_else(|_| json!(n.parse::<f64>().ok()))
}

/// The body that creates a work package: subject, the description (if not empty) as Markdown,
/// the type by its address, and the custom fields under their names. Choices go into the links.
pub fn create_body(
    subject: &str,
    description: &str,
    type_id: u64,
    extra: &[RequiredFieldValue],
) -> Value {
    let mut body = json!({
        "subject": subject,
        "_links": { "type": { "href": format!("/api/v3/types/{type_id}") } },
    });
    if !description.trim().is_empty() {
        body["description"] = json!({ "raw": description.trim() });
    }
    for field in extra {
        let id = field.id.as_str();
        match &field.value {
            RequiredFieldInput::Text(t) => body[id] = json!(t.trim()),
            RequiredFieldInput::Paragraph(t) => body[id] = json!({ "raw": t.trim() }),
            RequiredFieldInput::Number(n) => body[id] = number(n),
            RequiredFieldInput::Option(href) => {
                body["_links"][id] = json!({ "href": href.trim() });
            }
        }
    }
    body
}

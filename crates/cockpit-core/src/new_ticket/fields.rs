//! The fields a Jira project requires for a new ticket beyond the ones every ticket has, as the
//! user filled them in.

use serde::{Deserialize, Serialize};

/// Fields that a new ticket carries on its own; a [`RequiredFieldValue`] never replaces them.
pub const OWN_FIELDS: [&str; 5] = ["project", "issuetype", "summary", "description", "reporter"];

/// One filled in field of a new ticket.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RequiredFieldValue {
    /// Jira's field ID (`customfield_10011`, `environment`).
    pub id: String,
    pub value: RequiredFieldInput,
}

/// The value of a [`RequiredFieldValue`], by the kind of the field.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub enum RequiredFieldInput {
    /// A single-line text field.
    Text(String),
    /// A multi-line text field; Jira takes it as a rich-text document.
    Paragraph(String),
    /// A number as typed, with a point for decimals (`3`, `2.5`).
    Number(String),
    /// The ID of one of the allowed values of a single choice.
    Option(String),
}

/// May `id` be sent as a field of a new ticket? An ASCII letter followed by letters, digits or
/// `_`, and none of [`OWN_FIELDS`].
///
/// ```
/// use cockpit_core::new_ticket::is_extra_field_id;
/// assert!(is_extra_field_id("customfield_10011"));
/// assert!(is_extra_field_id("fixVersions"));
/// assert!(!is_extra_field_id("project"));
/// assert!(!is_extra_field_id("a.b"));
/// assert!(!is_extra_field_id(""));
/// ```
pub fn is_extra_field_id(id: &str) -> bool {
    id.starts_with(|c: char| c.is_ascii_alphabetic())
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !OWN_FIELDS.contains(&id)
}

impl RequiredFieldInput {
    /// Is there a value Jira can take? Texts and option IDs are not blank, a number is a finite
    /// number.
    pub fn is_filled(&self) -> bool {
        match self {
            RequiredFieldInput::Text(t)
            | RequiredFieldInput::Paragraph(t)
            | RequiredFieldInput::Option(t) => !t.trim().is_empty(),
            RequiredFieldInput::Number(n) => n.trim().parse::<f64>().is_ok_and(f64::is_finite),
        }
    }
}

/// Are these the fields of one ticket: every ID allowed and named once, every value filled?
pub fn fields_valid(fields: &[RequiredFieldValue]) -> bool {
    fields.iter().enumerate().all(|(i, f)| {
        is_extra_field_id(&f.id)
            && f.value.is_filled()
            && !fields[..i].iter().any(|other| other.id == f.id)
    })
}

/// An issue type ID as Jira gives it: digits only, so it can go into an address.
pub fn is_issue_type_id(id: &str) -> bool {
    !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())
}

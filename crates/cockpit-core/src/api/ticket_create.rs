//! Wire shapes of `GET /api/tickets/create-fields`: what a project requires for a new ticket beyond
//! the fields every ticket has.

use super::*;

/// One of the allowed values of a single choice.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RequiredFieldOption {
    pub id: String,
    pub name: String,
}

/// What a required field takes.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RequiredFieldKind {
    /// One line of text.
    Text,
    /// Several lines of text.
    Paragraph,
    Number,
    /// One of these values.
    Choice(Vec<RequiredFieldOption>),
    /// A type Cockpit cannot fill in, by Jira's name for it (`userpicker`, `array`).
    Unsupported(String),
}

/// A field Jira requires for a new ticket of one project and issue type, without a default.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct RequiredField {
    /// Jira's field ID (`customfield_10011`).
    pub id: String,
    /// The name people see in Jira (`Epic Name`).
    pub name: String,
    pub kind: RequiredFieldKind,
}

/// Response to `GET /api/tickets/create-fields?project=…&issue_type=…`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct RequiredFieldsResponse {
    /// `false` if no ticket provider is set up or its key is missing (the list is then empty).
    pub active: bool,
    #[serde(default)]
    pub fields: Vec<RequiredField>,
}

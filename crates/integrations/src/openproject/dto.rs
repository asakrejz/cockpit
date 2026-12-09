//! The parts of OpenProject's answers Cockpit reads. Every field is optional on the wire, so an
//! instance that leaves one out (or a newer version that adds others) still loads.

use serde::Deserialize;

/// One page of a collection: `total` counts all elements, `offset` is the page number
/// (starting at 1), `count` the elements of this page.
#[derive(Debug, Deserialize)]
pub struct Collection<T> {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub count: u64,
    #[serde(rename = "_embedded", default = "Embedded::empty")]
    embedded: Embedded<T>,
}

#[derive(Debug, Deserialize)]
struct Embedded<T> {
    #[serde(default = "Vec::new")]
    elements: Vec<T>,
}

impl<T> Embedded<T> {
    fn empty() -> Self {
        Self {
            elements: Vec::new(),
        }
    }
}

impl<T> Collection<T> {
    pub fn into_elements(self) -> Vec<T> {
        self.embedded.elements
    }
}

/// A link of a resource: `href` is null for an empty one (an unassigned ticket).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Link {
    #[serde(default)]
    pub href: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
}

impl Link {
    /// The number at the end of the address (`/api/v3/statuses/7` → 7).
    pub fn id(&self) -> Option<u64> {
        self.href.as_deref().and_then(id_of)
    }

    /// The title, if there is a link at all.
    pub fn title(&self) -> Option<&str> {
        self.title
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
    }
}

/// The number at the end of an address (`/api/v3/users/12`). `None` for anything else, such as
/// `/api/v3/users/me`.
pub fn id_of(href: &str) -> Option<u64> {
    href.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok())
}

/// A text with its format; Cockpit reads the Markdown source.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Formattable {
    #[serde(default)]
    pub raw: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct User {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Status {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "isClosed", default)]
    pub is_closed: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Project {
    pub id: u64,
    /// The short name in addresses (`demo-project`).
    #[serde(default)]
    pub identifier: String,
    #[serde(default)]
    pub name: String,
}

/// A version of a project: `open`, `locked` or `closed`, with optional dates (`2026-12-01`).
#[derive(Debug, Clone, Deserialize)]
pub struct Version {
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    #[serde(rename = "startDate", default)]
    pub start_date: Option<String>,
    #[serde(rename = "endDate", default)]
    pub end_date: Option<String>,
}

/// The links of a work package that Cockpit follows.
#[derive(Debug, Default, Deserialize)]
pub struct WorkPackageLinks {
    #[serde(default)]
    pub project: Link,
    #[serde(default)]
    pub status: Link,
    #[serde(default)]
    pub priority: Link,
    #[serde(rename = "type", default)]
    pub kind: Link,
    #[serde(default)]
    pub assignee: Link,
    #[serde(default)]
    pub author: Link,
    #[serde(default)]
    pub version: Link,
}

#[derive(Debug, Deserialize)]
pub struct WorkPackage {
    pub id: u64,
    /// The version of the content OpenProject checks an update against.
    #[serde(rename = "lockVersion", default)]
    pub lock_version: u64,
    #[serde(default)]
    pub subject: String,
    #[serde(default)]
    pub description: Option<Formattable>,
    #[serde(rename = "dueDate", default)]
    pub due_date: Option<String>,
    #[serde(rename = "updatedAt", default)]
    pub updated_at: String,
    #[serde(rename = "_links", default)]
    pub links: WorkPackageLinks,
}

/// An entry of the history of a work package: a comment, or a change that carries none.
#[derive(Debug, Deserialize)]
pub struct Activity {
    #[serde(default)]
    pub comment: Option<Formattable>,
    #[serde(rename = "createdAt", default)]
    pub created_at: String,
    #[serde(rename = "_links", default)]
    pub links: ActivityLinks,
}

#[derive(Debug, Default, Deserialize)]
pub struct ActivityLinks {
    #[serde(default)]
    pub user: Link,
}

/// A user, group or placeholder user a work package can be assigned to.
#[derive(Debug, Clone, Deserialize)]
pub struct Principal {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(rename = "_links", default)]
    pub links: PrincipalLinks,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct PrincipalLinks {
    #[serde(rename = "self", default)]
    pub this: Link,
}

impl Principal {
    /// The address that names the principal in a link (`/api/v3/users/5`, `/api/v3/groups/7`);
    /// a user's when the answer carries none.
    pub fn href(&self) -> String {
        self.links
            .this
            .href
            .clone()
            .filter(|h| h.starts_with("/api/v3/"))
            .unwrap_or_else(|| format!("/api/v3/users/{}", self.id))
    }
}

/// A work package type (`Task`, `Bug`, …).
#[derive(Debug, Clone, Deserialize)]
pub struct WorkPackageType {
    pub id: u64,
    #[serde(default)]
    pub name: String,
}

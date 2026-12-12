//! Explicit per-project overrides for the shared ticket status, independent of the provider.

use std::collections::BTreeMap;

use crate::TicketStatus;

pub type ProjectStatusOverrides = BTreeMap<String, StatusOverrides>;

#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(transparent)]
pub struct StatusOverrides(BTreeMap<String, TicketStatus>);

impl StatusOverrides {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The exact spelling of a status in the source, ignoring surrounding whitespace.
    pub fn of(&self, native: &str) -> Option<TicketStatus> {
        self.0.get(native.trim()).copied()
    }

    /// A configured target must use one of its explicitly mapped statuses. This prevents
    /// a write to an unrelated fallback when the source does not allow the desired transition.
    pub fn accepts(&self, native: &str, target: TicketStatus, inferred: TicketStatus) -> bool {
        match self.of(native) {
            Some(mapped) => mapped == target,
            None => !self.0.values().any(|&mapped| mapped == target) && inferred == target,
        }
    }
}

pub fn for_project<'a>(projects: &'a ProjectStatusOverrides, project: &str) -> &'a StatusOverrides {
    static EMPTY: std::sync::LazyLock<StatusOverrides> =
        std::sync::LazyLock::new(StatusOverrides::default);
    projects.get(project).unwrap_or(&EMPTY)
}

#[cfg(test)]
mod tests;

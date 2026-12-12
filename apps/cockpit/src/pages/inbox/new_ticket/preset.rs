//! Opening the dialog "New ticket" with fields filled in. A page asks with
//! [`NewTicketRequest::open`]; the [`super::NewTicketDialog`] mounted on that page takes the
//! request and opens.

use cockpit_core::pr_ticket::TicketText;
use cockpit_core::{PrKey, Sprint};
use leptos::prelude::*;

/// What the dialog starts with. A `None` leaves that part of the dialog as it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NewTicketPreset {
    /// The project, as the provider names it (Jira: the key; GitHub Projects: the node ID).
    pub project: Option<String>,
    /// Title and description.
    pub text: Option<TicketText>,
    /// The review that will be linked in Cockpit when creation succeeds.
    pub from_pr: Option<PrKey>,
    /// The sprint, taken only together with `project` and only where the provider plans in
    /// sprints; `None` is the backlog.
    pub sprint: Option<Sprint>,
}

/// The preset waiting for a dialog; the app provides one as context.
#[derive(Clone, Copy, Default)]
pub struct NewTicketRequest(RwSignal<Option<NewTicketPreset>>);

impl NewTicketRequest {
    /// The request of the app. Call it while a component is built, not in an event handler.
    pub fn of_app() -> Self {
        expect_context()
    }

    /// Asks for the dialog with `preset`.
    pub fn open(self, preset: NewTicketPreset) {
        self.0.set(Some(preset));
    }

    /// The waiting preset, handed out once. An effect that calls this runs again on the next
    /// [`NewTicketRequest::open`].
    pub(super) fn take(self) -> Option<NewTicketPreset> {
        let preset = self.0.get();
        if preset.is_some() {
            self.0.set(None);
        }
        preset
    }
}

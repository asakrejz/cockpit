//! "Create ticket" for a pull request without a ticket: opens the dialog "New ticket" with the
//! pull request's title and description and the project the inbox would choose.

use super::*;
use crate::pages::inbox::new_ticket::preset::{NewTicketPreset, NewTicketRequest};

/// The button; nothing if the pull request has a ticket ([`Review::lacks_ticket`]) or the ticket
/// provider is not connected or takes no new tickets.
pub(super) fn create_button(store: Store, r: &Review) -> Option<impl IntoView + use<>> {
    let request = NewTicketRequest::of_app();
    let text = StoredValue::new(r.ticket_text());
    let pr = StoredValue::new(r.key());
    let create = move |_| {
        request.open(NewTicketPreset {
            project: store
                .ticket_provider()
                .and_then(|p| store.ws.with_untracked(|w| w.default_ticket_project(p))),
            text: Some(text.get_value()),
            from_pr: Some(pr.get_value()),
            ..Default::default()
        });
    };
    (r.lacks_ticket() && cockpit_core::repo_name_valid(&r.repo)).then(|| {
        view! {
            <Show when=move || store.can_create_ticket()>
                <Button size=ControlSize::Small on_click=create>
                    {t!(TicketPresetFromPr)}
                </Button>
            </Show>
        }
    })
}

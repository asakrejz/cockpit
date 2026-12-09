//! The sprint of a Jira ticket: a choice of the open sprints of the project's boards and the
//! backlog. Names and order come from Jira (`GET /api/tickets/iterations`, read only); choosing one
//! dispatches `Action::MoveToSprint`, which goes to Jira before it is booked.

use super::*;
use cockpit_core::sprints::sprint_choices;
use cockpit_core::{Sprint, SprintState};
use leptos::task::spawn_local;

/// The value of the backlog in the choice (sprint IDs are digits).
pub(super) const BACKLOG: &str = "backlog";
/// The value of a current sprint that has no usable ID (a state from before IDs were kept); it
/// is shown, but choosing it does nothing.
const CURRENT: &str = "current";

/// The text of a sprint in a choice.
pub(super) fn label(s: &Sprint) -> String {
    match s.state {
        SprintState::Active => t!(InboxDetailSprintActive, name = s.name.clone()),
        SprintState::Future | SprintState::Closed => s.name.clone(),
    }
}

/// The sprint picker for one Jira ticket (`item` is the id, `project` the key of its project).
#[component]
pub(super) fn SprintField(store: Store, item: String, project: String) -> impl IntoView {
    let id = StoredValue::new(item);
    let listed = RwSignal::new(Vec::<Sprint>::new());
    let complete = RwSignal::new(true);
    spawn_local(async move {
        // Without Jira or on an error the current sprint and the backlog are all there is.
        if let Ok(answer) = server::fetch_ticket_iterations(&project).await
            && answer.active
        {
            complete.set(answer.complete);
            listed.set(answer.iterations);
        }
    });

    let current = Memo::new(move |_| {
        store.ws.with(|w| {
            w.item(&id.get_value())
                .and_then(|i| i.open_sprint().cloned())
        })
    });
    let choices = Memo::new(move |_| {
        let known: Vec<Sprint> = current.get().into_iter().collect();
        listed.with(|l| sprint_choices(l, &known))
    });
    // The current sprint is among the choices unless Jira's ID of it is unknown.
    let current_unlisted = move || {
        current
            .get()
            .filter(|c| c.jira_id().is_none())
            .map(|c| (CURRENT.to_string(), label(&c)))
    };
    let options = Signal::derive(move || {
        current_unlisted()
            .into_iter()
            .chain(choices.get().iter().map(|s| (s.id.clone(), label(s))))
            .chain(std::iter::once((
                BACKLOG.to_string(),
                t!(InboxDetailSprintBacklog),
            )))
            .collect::<Vec<_>>()
    });
    let value = Signal::derive(move || match current.get() {
        None => BACKLOG.to_string(),
        Some(c) if c.jira_id().is_some() => c.id,
        Some(_) => CURRENT.to_string(),
    });
    let on_change = move |v: String| {
        let sprint = match v.as_str() {
            BACKLOG => None,
            CURRENT => return,
            id => match choices.with_untracked(|c| c.iter().find(|s| s.id == id).cloned()) {
                Some(s) => Some(s),
                None => return,
            },
        };
        let _ = store.dispatch(Action::MoveToSprint {
            item: id.get_value(),
            sprint,
        });
    };

    view! {
        <div class="ck-sprint ui-vstack ui-gap-4">
            <Select
                options=options
                value=value
                on_change=on_change
                aria_label=t!(InboxDetailSprint)
            />
            <Show when=move || !complete.get()>
                <p class="t-footnote t-secondary">{t!(InboxDetailSprintIncomplete)}</p>
            </Show>
        </div>
    }
}

//! The planning view of the inbox: the open Jira tickets of one project grouped by sprint like
//! Jira's backlog, with a choice of several tickets and one move for all of them. The sprints
//! come from `GET /api/tickets/iterations` (read only); a move dispatches one `Action::MoveToSprint`
//! per ticket.

use super::new_ticket::preset::{NewTicketPreset, NewTicketRequest};
use super::*;
use cockpit_core::sprints::{PlanSection, plan_sections, plan_targets};
use cockpit_core::{Sprint, SprintState, SprintView};
use leptos::task::spawn_local;

/// The value of the backlog in the move choice (sprint IDs are digits).
const BACKLOG: &str = "backlog";

/// State of the planning view, shared by the list and the bar above it.
#[derive(Clone, Copy)]
pub(super) struct Plan {
    /// The sprint view is "Planning".
    pub on: Memo<bool>,
    /// The project it shows ([`cockpit_core::Workspace::plan_project`]).
    pub project: Memo<Option<String>>,
    /// The open sprints Jira lists for the project.
    listed: RwSignal<Vec<Sprint>>,
    /// Jira's list is whole (`false` when the boards could not be read).
    complete: RwSignal<bool>,
    /// The IDs of the chosen tickets.
    chosen: RwSignal<Vec<String>>,
}

/// Sets up the planning view: the sprints of the project load whenever the view turns on or
/// the project changes.
pub(super) fn use_plan(store: Store, inbox_filter: Memo<InboxFilter>) -> Plan {
    let on = Memo::new(move |_| inbox_filter.with(|f| f.sprint == SprintView::Plan));
    let project = Memo::new(move |_| {
        if !on.get() {
            return None;
        }
        let provider = store.ticket_provider()?;
        store.ws.with(|w| w.plan_project(provider))
    });
    let plan = Plan {
        on,
        project,
        listed: RwSignal::new(Vec::new()),
        complete: RwSignal::new(true),
        chosen: RwSignal::new(Vec::new()),
    };
    Effect::new(move |_| {
        plan.listed.set(Vec::new());
        plan.complete.set(true);
        plan.chosen.set(Vec::new());
        let Some(p) = project.get() else { return };
        spawn_local(async move {
            if let Ok(answer) = server::fetch_ticket_iterations(&p).await
                && answer.active
                && project.get_untracked().as_deref() == Some(p.as_str())
            {
                plan.complete.set(answer.complete);
                plan.listed.set(answer.iterations);
            }
        });
    });
    plan
}

impl Plan {
    /// The sections of the entries in `list`; empty without a project.
    fn sections(&self, list: &[Item]) -> Vec<PlanSection> {
        let Some(project) = self.project.get() else {
            return Vec::new();
        };
        let refs: Vec<&Item> = list.iter().collect();
        self.listed
            .with(|listed| plan_sections(&refs, &project, listed))
    }

    /// The entries of `list` in the order of the sections; entries outside of them drop out.
    pub fn ordered(&self, list: Vec<Item>) -> Vec<Item> {
        let order: Vec<String> = self
            .sections(&list)
            .into_iter()
            .flat_map(|s| s.items)
            .collect();
        let mut list = list;
        list.retain(|i| order.contains(&i.id));
        list.sort_by_key(|i| order.iter().position(|id| *id == i.id));
        list
    }

    fn toggle(&self, ids: &[String], on: bool) {
        self.chosen.update(|chosen| {
            chosen.retain(|c| !ids.contains(c));
            if on {
                chosen.extend(ids.iter().cloned());
            }
        });
    }
}

fn sprint_label(sprint: Option<&Sprint>) -> String {
    match sprint {
        None => t!(InboxDetailSprintBacklog),
        Some(s) if s.state == SprintState::Active => {
            t!(InboxDetailSprintActive, name = s.name.clone())
        }
        Some(s) => s.name.clone(),
    }
}

/// "Which project?" when the planning view has none.
pub(super) fn no_project(open_filter: RwSignal<bool>) -> impl IntoView {
    view! {
        <li class="ck-empty">
            <EmptyState
                title=t!(InboxPlanNoProjectTitle)
                text=t!(InboxPlanNoProjectText)
                icon=icons::TASKS
            >
                <Button size=ControlSize::Small on_click=move |_| open_filter.set(true)>
                    {t!(InboxPlanChooseProject)}
                </Button>
            </EmptyState>
        </li>
    }
}

/// The grouped list: a head per section, then its tickets with a checkbox each.
pub(super) fn list(
    store: Store,
    plan: Plan,
    list: Vec<Item>,
    active: Option<String>,
    filter: Filter,
) -> impl IntoView {
    let sections = plan.sections(&list);
    let new_ticket = NewTicketRequest::of_app();
    let note = (!plan.complete.get()).then(|| {
        view! { <li class="ck-planning__note t-footnote t-secondary">{t!(InboxDetailSprintIncomplete)}</li> }
    });
    let groups = sections
        .into_iter()
        .map(|section| {
            let rows = section
                .items
                .iter()
                .filter_map(|id| list.iter().find(|i| i.id == *id).cloned())
                .map(|item| {
                    let selected = active.as_deref() == Some(item.id.as_str());
                    plan_row(store, plan, item, selected, filter)
                })
                .collect_view();
            let head = head(store, plan, new_ticket, section);
            view! {
                {head}
                {rows}
            }
        })
        .collect_view();
    view! {
        {note}
        {groups}
    }
}

/// The head of a section: its checkbox, the sprint, the number of tickets and, where the
/// provider takes new tickets in a sprint, "New ticket" in the planning project and the sprint of
/// the section.
fn head(
    store: Store,
    plan: Plan,
    new_ticket: NewTicketRequest,
    section: PlanSection,
) -> impl IntoView {
    let sprint = StoredValue::new(section.sprint.clone());
    let create = move |_| {
        new_ticket.open(NewTicketPreset {
            project: plan.project.get_untracked(),
            text: None,
            sprint: sprint.get_value(),
            ..Default::default()
        });
    };
    let name = sprint_label(section.sprint.as_ref());
    let select_label = t!(InboxPlanSelectSection, name = name.clone());
    let ids = StoredValue::new(section.items.clone());
    let all = move || {
        let ids = ids.get_value();
        !ids.is_empty() && plan.chosen.with(|c| ids.iter().all(|id| c.contains(id)))
    };
    let n = section.items.len();
    view! {
        <li class="ck-planning__head">
            <Show when=move || store.can_move_between_sprints()>
                <input
                    type="checkbox"
                    aria-label=select_label.clone()
                    disabled=n == 0
                    prop:checked=all
                    on:change=move |ev| plan.toggle(&ids.get_value(), event_target_checked(&ev))
                />
            </Show>
            // Name above count, so that the name keeps its width next to the button.
            <span class="ui-vstack ui-gap-0 ui-grow">
                <span class="t-headline ck-ellipsis">{name}</span>
                <span class="t-footnote t-secondary ui-text-nowrap">{t!(InboxPlanCount, n = n)}</span>
            </span>
            <span class="ui-flex-none">
                <Show when=move || store.can_create_ticket_in_sprint()>
                    <Button variant=ButtonStyle::Borderless size=ControlSize::Small on_click=create>
                        {t!(TicketPresetSection)}
                    </Button>
                </Show>
            </span>
        </li>
    }
}

/// A ticket of the list: its checkbox next to the usual row.
fn plan_row(store: Store, plan: Plan, item: Item, selected: bool, filter: Filter) -> impl IntoView {
    let id = StoredValue::new(item.id.clone());
    let key = item.display_key();
    let chosen = move || plan.chosen.with(|c| c.contains(&id.get_value()));
    view! {
        <li class="ck-planning__row">
            <Show when=move || store.can_move_between_sprints()>
                <input
                    type="checkbox"
                    aria-label=t!(InboxPlanSelect, key = key.clone())
                    prop:checked=chosen
                    on:change=move |ev| plan.toggle(&[id.get_value()], event_target_checked(&ev))
                />
            </Show>
            <button
                class="ui-inbox-row"
                type="button"
                aria-pressed=selected.to_string()
                on:click=move |_| open(&id.get_value(), filter, store)
            >
                {row_body(store, item)}
            </button>
        </li>
    }
}

/// The bar above the list while tickets are chosen: how many, where to move them, and a way
/// to clear the choice. The bar closes after a move, which also resets its choice.
pub(super) fn bar(store: Store, plan: Plan, items: Memo<Vec<Item>>) -> impl IntoView {
    let targets = Memo::new(move |_| items.with(|l| plan_targets(&plan.sections(l))));
    let options = Signal::derive(move || {
        std::iter::once((String::new(), t!(InboxPlanMoveTo)))
            .chain(
                targets
                    .get()
                    .iter()
                    .map(|s| (s.id.clone(), sprint_label(Some(s)))),
            )
            .chain(std::iter::once((
                BACKLOG.to_string(),
                t!(InboxDetailSprintBacklog),
            )))
            .collect::<Vec<_>>()
    });
    let move_to = move |v: String| {
        let target = match v.as_str() {
            "" => return,
            BACKLOG => None,
            id => match targets.with_untracked(|t| t.iter().find(|s| s.id == id).cloned()) {
                Some(s) => Some(s),
                None => return,
            },
        };
        let ids = plan.chosen.get_untracked();
        let moves = store
            .ws
            .with_untracked(|w| w.sprint_moves(&ids, target.as_ref()));
        for action in moves {
            let _ = store.dispatch(action);
        }
        plan.chosen.set(Vec::new());
    };
    view! {
        <Show when=move || {
            store.can_move_between_sprints() && plan.on.get() && plan.chosen.with(|c| !c.is_empty())
        }>
            <div class="ck-planning__bar" role="toolbar" aria-label=t!(InboxPlanBar)>
                <span class="t-subheadline ui-text-nowrap">
                    {move || t!(InboxPlanSelected, n = plan.chosen.with(Vec::len))}
                </span>
                <Select
                    options=options
                    value=String::new()
                    on_change=move_to
                    aria_label=t!(InboxPlanMoveTo)
                    compact=true
                />
                <Button size=ControlSize::Small on_click=move |_| plan.chosen.set(Vec::new())>
                    {t!(InboxPlanClear)}
                </Button>
            </div>
        </Show>
    }
}

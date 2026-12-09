//! The optional fields of a new Jira ticket: sprint, assignee and priority. Each starts at "not
//! chosen" and is reset when the project changes.

use cockpit_core::Sprint;
use cockpit_core::sprints::sprint_choices;
use leptos::task::spawn_local;

use super::super::assignee::{Ask, PersonSearch, person_label};
use super::super::sprint::{BACKLOG, label as sprint_label};
use super::super::*;

/// The value of "not chosen" in the priority select (no priority has an empty ID).
const DEFAULT: &str = "";

/// What the optional fields hold; `None` leaves the field to Jira.
#[derive(Clone, Copy)]
pub(super) struct Choices {
    pub(super) sprint: RwSignal<Option<Sprint>>,
    pub(super) assignee: RwSignal<Option<Person>>,
    pub(super) priority: RwSignal<Option<Priority>>,
    /// The project the choices were made for.
    project: StoredValue<String>,
}

impl Choices {
    pub(super) fn new() -> Self {
        Self {
            sprint: RwSignal::new(None),
            assignee: RwSignal::new(None),
            priority: RwSignal::new(None),
            project: StoredValue::new(String::new()),
        }
    }

    pub(super) fn reset(&self) {
        self.sprint.set(None);
        self.assignee.set(None);
        self.priority.set(None);
    }

    /// Starts over for `project` with `sprint` chosen and nothing else.
    pub(super) fn start(&self, project: &str, sprint: Option<Sprint>) {
        self.project.set_value(project.to_string());
        self.reset();
        self.sprint.set(sprint);
    }

    /// Drops the choices made for another project.
    fn follow(&self, project: &str) {
        if self.project.with_value(|p| p != project) {
            self.project.set_value(project.to_string());
            self.reset();
        }
    }
}

/// The fields of the dialog for `project`. The sprints load whenever the dialog opens or the
/// project changes; the person search asks Jira about the chosen project.
#[component]
pub(super) fn ChoiceFields(
    store: Store,
    project: RwSignal<String>,
    choices: Choices,
) -> impl IntoView {
    let listed = RwSignal::new(Vec::<Sprint>::new());
    let complete = RwSignal::new(true);

    Effect::new(move |_| {
        let p = project.get();
        choices.follow(&p);
        listed.set(Vec::new());
        complete.set(true);
        if p.is_empty() {
            return;
        }
        spawn_local(async move {
            // Without Jira or on an error the backlog is all there is.
            if let Ok(answer) = server::fetch_ticket_iterations(&p).await
                && answer.active
                && project.try_get_untracked().is_some_and(|now| now == p)
            {
                complete.try_set(answer.complete);
                listed.try_set(answer.iterations);
            }
        });
    });

    // The chosen sprint stays among them while the list is not there.
    let sprints = Memo::new(move |_| {
        let chosen: Vec<Sprint> = choices.sprint.get().into_iter().collect();
        listed.with(|l| sprint_choices(l, &chosen))
    });
    let sprint_options = Signal::derive(move || {
        sprints
            .get()
            .iter()
            .map(|s| (s.id.clone(), sprint_label(s)))
            .chain(std::iter::once((
                BACKLOG.to_string(),
                t!(InboxDetailSprintBacklog),
            )))
            .collect::<Vec<_>>()
    });
    let sprint_value = Signal::derive(move || {
        choices
            .sprint
            .with(|s| s.as_ref().map_or(BACKLOG.to_string(), |s| s.id.clone()))
    });
    let on_sprint = move |v: String| {
        let sprint = sprints.with_untracked(|l| l.iter().find(|s| s.id == v).cloned());
        choices.sprint.set(sprint);
    };

    let assignee_value = Signal::derive(move || {
        choices.assignee.with(|a| match a {
            Some(person) => person_label(person),
            None => t!(InboxNewTicketJiraDefault),
        })
    });

    let priority_options = Signal::derive(|| {
        std::iter::once((DEFAULT.to_string(), t!(InboxNewTicketJiraDefault)))
            .chain(Priority::IDS.iter().filter_map(|id| {
                let p = Priority::from_id(id)?;
                Some((id.to_string(), labels::priority(p)))
            }))
            .collect::<Vec<_>>()
    });
    let priority_value = Signal::derive(move || {
        choices
            .priority
            .get()
            .map_or(DEFAULT, |p| p.id())
            .to_string()
    });

    view! {
        <Select
            options=sprint_options
            value=sprint_value
            label=t!(InboxNewTicketSprint)
            on_change=on_sprint
        />
        <Show when=move || !complete.get()>
            <p class="t-footnote t-secondary">{t!(InboxDetailSprintIncomplete)}</p>
        </Show>
        // Built anew for another project, so no search result of the old one stays.
        {move || {
            let ask = Some(project.get()).filter(|p| !p.is_empty()).map(Ask::Jira);
            view! {
                <PersonSearch
                    store=store
                    ask=ask
                    label=t!(InboxNewTicketAssignee)
                    value=assignee_value
                    default_label=t!(InboxNewTicketJiraDefault)
                    on_pick=move |person| choices.assignee.set(person)
                />
            }
        }}
        <Select
            options=priority_options
            value=priority_value
            label=t!(InboxNewTicketPriority)
            on_change=move |v: String| choices.priority.set(Priority::from_id(&v))
        />
    }
}

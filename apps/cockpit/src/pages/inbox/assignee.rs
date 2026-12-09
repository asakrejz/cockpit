//! The assignee of a ticket: a search field with suggestions instead of a list of all names.
//!
//! First the people already known from the synced tickets are searched (local, instant). After
//! a short pause in typing the server is asked who Jira would let you assign tickets of the
//! project to (`GET /api/tickets/assignable`, read only); both lists are merged.
//! [`PersonSearch`] is the search field on its own; [`AssigneeField`] puts it on an existing
//! ticket, where choosing someone dispatches `Action::AssignTicket`.

use std::time::Duration;

use super::*;
use cockpit_core::{AssigneesOf, people_search};
use leptos::task::spawn_local;

/// Pause in typing before the provider is asked.
const DEBOUNCE: Duration = Duration::from_millis(250);
const ME: &str = "me";
const NOBODY: &str = "unassigned";
/// The quick choice that stands for no choice.
const DEFAULT: &str = "default";

/// Whom to ask for suggestions: what [`AssigneesOf`] says the provider lists people of.
#[derive(Clone)]
pub(super) enum Ask {
    /// The project (its key).
    Project(String),
    /// The repository of the issue (`owner/name`).
    Repository(String),
}

impl Ask {
    /// The question for a provider that lists the people `of`, if the project or repository
    /// it needs is known.
    pub(super) fn of(of: AssigneesOf, project: &str, repo: &str) -> Option<Ask> {
        let (project, repo) = (project.trim(), repo.trim());
        match of {
            AssigneesOf::Project => (!project.is_empty()).then(|| Ask::Project(project.into())),
            AssigneesOf::Repository => (!repo.is_empty()).then(|| Ask::Repository(repo.into())),
        }
    }
}

/// The text a chosen person shows in the field.
pub(super) fn person_label(person: &Person) -> String {
    match person {
        p if *p == Person::me() => t!(InboxDetailAssigneeMe),
        p if p.nobody => t!(InboxDetailAssigneeUnassigned),
        p => p.name.clone(),
    }
}

/// The person picker for one ticket (`item` is the id). The suggestions come from where the
/// provider of the ticket lists its people: the project of the ticket or the repository of the
/// issue.
#[component]
pub(super) fn AssigneeField(store: Store, item: String) -> impl IntoView {
    let ask = store.ws.with_untracked(|w| {
        let item = w.item(&item)?;
        Ask::of(
            item.capabilities().assign?,
            item.project().unwrap_or_default(),
            item.repo.as_deref().unwrap_or_default(),
        )
    });
    let id = StoredValue::new(item);

    // The current assignee as the text of the field.
    let current = Signal::derive(move || {
        store.ws.with(|w| {
            w.item(&id.get_value())
                .map(|i| person_label(&i.owner))
                .unwrap_or_default()
        })
    });
    let on_pick = move |person: Option<Person>| {
        if let Some(person) = person {
            let _ = store.dispatch(Action::AssignTicket {
                item: id.get_value(),
                person,
            });
        }
    };

    view! {
        <div class="ck-assignee">
            <PersonSearch
                store=store
                ask=ask
                label=t!(InboxDetailAssignedTo)
                label_hidden=true
                value=current
                on_pick=on_pick
            />
        </div>
    }
}

/// A search field for a person, with "me" and "unassigned" as quick choices. With
/// `default_label` a further quick choice comes first, which picks `None`.
#[component]
pub(super) fn PersonSearch(
    store: Store,
    /// Whom to ask besides the people already known; `None` searches only those.
    ask: Option<Ask>,
    #[prop(into)] label: String,
    #[prop(optional)] label_hidden: bool,
    /// The current choice as text.
    #[prop(into)]
    value: Signal<String>,
    #[prop(optional, into)] default_label: Option<String>,
    #[prop(into)] on_pick: Callback<Option<Person>>,
) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let remote = RwSignal::new(Vec::<Person>::new());
    let busy = RwSignal::new(false);
    // Which question is the current one; answers to older ones are dropped.
    let generation = StoredValue::new(0u32);
    // After a pause in typing: ask Jira (if there is a project and enough text).
    Effect::new(move |_| {
        let text = query.get().trim().to_string();
        let n = generation.get_value().wrapping_add(1);
        generation.set_value(n);
        remote.set(Vec::new());
        busy.set(false);
        let Some(ask) = ask.clone() else {
            return;
        };
        if text.chars().count() < people_search::MIN_QUERY_CHARS {
            return;
        }
        set_timeout(
            move || {
                if generation.try_get_value() != Some(n) {
                    return;
                }
                busy.set(true);
                spawn_local(async move {
                    let answer = match &ask {
                        Ask::Project(project) => {
                            server::fetch_ticket_assignable(project, "", &text).await
                        }
                        Ask::Repository(repo) => {
                            server::fetch_ticket_assignable("", repo, &text).await
                        }
                    };
                    if generation.try_get_value() != Some(n) {
                        return;
                    }
                    busy.set(false);
                    // Without a provider or on an error the local search is all there is.
                    if let Ok(found) = answer {
                        remote.set(found.people);
                    }
                });
            },
            DEBOUNCE,
        );
    });

    // Found people by name; the ids of the options map back to a person.
    let found = Memo::new(move |_| {
        let text = query.get();
        let local = store.ws.with(|w| w.people());
        people_search::search(&local, &remote.get(), &text)
    });
    let options = Signal::derive(move || {
        let mut list: Vec<ComboOption> = default_label
            .iter()
            .map(|l| ComboOption::new(DEFAULT, l.clone()).initials("–"))
            .collect();
        list.extend([
            ComboOption::new(ME, t!(InboxDetailAssigneeMe))
                .initials(Person::me().initials_in(lang())),
            ComboOption::new(NOBODY, t!(InboxDetailAssigneeUnassigned)).initials("–"),
        ]);
        let people = found.get();
        if !people.is_empty()
            && let Some(last) = list.last_mut()
        {
            last.divider = true;
        }
        // You are the first quick choice already.
        list.extend(
            people
                .into_iter()
                .filter(|p| *p != Person::me())
                .map(|p| ComboOption::new(format!("p:{}", p.name), p.name).initials(p.initials)),
        );
        list
    });

    let on_select = move |option: String| {
        let person = match option.as_str() {
            DEFAULT => None,
            ME => Some(Person::me()),
            NOBODY => Some(Person::nobody()),
            other => {
                let name = other.strip_prefix("p:").unwrap_or(other);
                match found.with_untracked(|f| f.iter().find(|p| p.name == name).cloned()) {
                    Some(p) => Some(p),
                    None => return,
                }
            }
        };
        on_pick.run(person);
    };

    view! {
        <Combobox
            label=label
            label_hidden=label_hidden
            value=value
            query=query
            options=options
            on_select=on_select
            placeholder=t!(InboxDetailAssigneePlaceholder)
            empty_text=t!(InboxDetailAssigneeEmpty)
            busy=busy
            busy_text=t!(InboxDetailAssigneeSearching)
        />
    }
}

//! The dialog for a new ticket, the same for every ticket provider: which fields it shows is
//! what [`Capabilities`] of the chosen provider say a new ticket is made of (project, issue
//! type, repository, start column, sprint, assignee, priority, required fields). Projects, issue
//! types and the other lists come from the provider (read only) when the dialog opens; only the
//! click on "Create" sends `Action::CreateTicket`, which the provider answers before anything is
//! booked.

use cockpit_core::api::TicketProject;
use cockpit_core::new_ticket::ticket_project_label;
use cockpit_core::{Creation, NewTicket, TicketProvider, TicketStatus};
use leptos::task::spawn_local;

use super::draft::{DraftFields, DraftSection};
use super::*;
use fields::{ChoiceFields, Choices};

mod fields;

mod required;
use required::{Required, RequiredFields};

pub mod preset;

/// The projects to choose from: those the provider lists, plus the known ones it left out, by
/// name.
fn offered(
    provider: TicketProvider,
    known: Vec<(String, String)>,
    remote: &[TicketProject],
) -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = remote
        .iter()
        .map(|p| {
            (
                p.key.clone(),
                ticket_project_label(provider, &p.key, &p.name),
            )
        })
        .collect();
    for known in known {
        if !list.iter().any(|(k, _)| *k == known.0) {
            list.push(known);
        }
    }
    list.sort_by_key(|a| a.1.to_lowercase());
    list
}

/// The button "New ticket" with its dialog; no button unless the ticket provider is connected
/// and takes new tickets, or with `button` off, where only [`preset::NewTicketRequest`] opens
/// the dialog.
#[component]
pub fn NewTicketDialog(store: Store, #[prop(default = true)] button: bool) -> impl IntoView {
    let open = RwSignal::new(false);
    let sending = RwSignal::new(false);
    let from_pr = RwSignal::new(None::<cockpit_core::PrKey>);
    let problem = RwSignal::new(None::<String>);
    let caps = Memo::new(move |_| store.ticket_capabilities());
    let creation = Memo::new(move |_| caps.get().create.unwrap_or(NO_CREATION));
    let projects = RwSignal::new(Vec::<(String, String)>::new());
    let types = RwSignal::new(Vec::<(String, String)>::new());
    let project = RwSignal::new(String::new());
    let issue_type = RwSignal::new(String::new());
    let repo = RwSignal::new(String::new());
    let status = RwSignal::new(String::new());
    let summary = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let choices = Choices::new();
    let required = Required::new(open, project, issue_type);

    let request = preset::NewTicketRequest::of_app();
    Effect::new(move |_| {
        if sending.get() {
            return;
        }
        let Some(preset) = request.take() else { return };
        if let Some(pr) = &preset.from_pr {
            repo.set(pr.repo.clone());
        }
        from_pr.set(preset.from_pr);
        problem.set(None);
        if let Some(key) = preset.project {
            choices.start(&key, preset.sprint);
            project.set(key);
        }
        if let Some(text) = preset.text {
            summary.set(text.summary);
            description.set(text.description);
        }
        open.set(true);
    });

    // A provider that is switched while the page is open has other projects, types and choices.
    Effect::new(move |previous: Option<Option<TicketProvider>>| {
        let now = store.ticket_provider();
        if previous.flatten().is_some_and(|before| Some(before) != now) {
            projects.set(Vec::new());
            types.set(Vec::new());
            project.set(String::new());
            issue_type.set(String::new());
            status.set(String::new());
            choices.reset();
        }
        now
    });

    // The projects load the first time the dialog opens; the projects the workspace already
    // knows fill in if the provider's list fails.
    Effect::new(move |_| {
        let Some(provider) = store.ticket_provider() else {
            return;
        };
        if !open.get() || !projects.with_untracked(Vec::is_empty) {
            return;
        }
        let known = store
            .ws
            .with_untracked(|w| w.known_ticket_projects(provider));
        if project.get_untracked().is_empty() {
            let start = store
                .ws
                .with_untracked(|w| w.default_ticket_project(provider))
                .or_else(|| known.first().map(|(id, _)| id.clone()));
            project.set(start.unwrap_or_default());
        }
        projects.set(known.clone());
        spawn_local(async move {
            match server::fetch_ticket_projects().await {
                Ok(r) if r.active => projects.set(offered(provider, known, &r.projects)),
                Ok(_) | Err(CallError::Unreachable) => {}
                Err(e) => store.notify(t!(InboxNewTicketProjectsFailed, message = e.message())),
            }
            if project.get_untracked().is_empty()
                && let Some((key, _)) = projects.get_untracked().first()
            {
                project.set(key.clone());
            }
        });
    });

    // The repository starts at the first one the workspace knows.
    Effect::new(move |_| {
        if open.get() && creation.with(|c| c.repository) && repo.with_untracked(String::is_empty) {
            repo.set(
                store
                    .ws
                    .with_untracked(|w| w.item_repos().into_iter().next().unwrap_or_default()),
            );
        }
    });

    // The issue types follow the chosen project.
    Effect::new(move |_| {
        let p = project.get();
        if !open.get() || p.is_empty() || !creation.with(|c| c.issue_types) {
            return;
        }
        types.set(Vec::new());
        spawn_local(async move {
            match server::fetch_ticket_issue_types(&p).await {
                Ok(r) if project.get_untracked() == p => {
                    required.offer(&p, &r.types);
                    let list: Vec<(String, String)> = r
                        .types
                        .into_iter()
                        .map(|t| (t.name.clone(), t.name))
                        .collect();
                    if !list.iter().any(|(n, _)| *n == issue_type.get_untracked()) {
                        issue_type.set(list.first().map(|(n, _)| n.clone()).unwrap_or_default());
                    }
                    types.set(list);
                }
                Ok(_) | Err(CallError::Unreachable) => {}
                Err(e) => store.notify(t!(InboxNewTicketTypesFailed, message = e.message())),
            }
        });
    });

    // The columns a ticket can start in follow the chosen project; a column the new project
    // lacks is dropped.
    let columns = Memo::new(move |_| {
        store.ws.with(|w| {
            w.project_start_statuses(&project.get())
                .into_iter()
                .map(|s| (s.id().to_string(), labels::ticket_status(s)))
                .collect::<Vec<_>>()
        })
    });
    Effect::new(move |_| {
        let chosen = status.get_untracked();
        if !chosen.is_empty() && columns.with(|c| !c.iter().any(|(id, _)| *id == chosen)) {
            status.set(String::new());
        }
    });

    let ready = move || {
        let c = creation.get();
        !sending.get()
            && store.can_create_ticket()
            && !project.with(String::is_empty)
            && !summary.with(|s| s.trim().is_empty())
            && (!c.issue_types || !issue_type.with(String::is_empty))
            && (!c.repository || !repo.with(|r| r.trim().is_empty()))
            && (!c.required_fields || required.ready())
    };
    let create = move |_| {
        let (Some(provider), true) = (store.ticket_provider(), ready()) else {
            return;
        };
        let (c, can) = (creation.get_untracked(), caps.get_untracked());
        let ticket = NewTicket {
            provider: Some(provider),
            from_pr: from_pr.get_untracked(),
            project: project.get_untracked(),
            issue_type: c.issue_types.then(|| issue_type.get_untracked()),
            title: summary.get_untracked(),
            description: description.get_untracked(),
            status: c
                .initial_status
                .then(|| TicketStatus::from_id(&status.get_untracked()))
                .flatten(),
            iteration: choices
                .sprint
                .get_untracked()
                .filter(|_| can.moves_between_sprints()),
            assignee: choices
                .assignee
                .get_untracked()
                .filter(|_| can.assign.is_some()),
            priority: choices
                .priority
                .get_untracked()
                .filter(|_| can.set_priority),
            fields: if c.required_fields {
                required.fields()
            } else {
                Vec::new()
            },
            repo: c
                .repository
                .then(|| repo.get_untracked().trim().to_string()),
            ..NewTicket::default()
        };
        sending.set(true);
        problem.set(None);
        spawn_local(async move {
            let result = store.submit(Action::CreateTicket(Box::new(ticket))).await;
            if sending.is_disposed() {
                return;
            }
            match result {
                Ok(()) => {
                    open.set(false);
                    from_pr.set(None);
                    required.clear();
                    summary.set(String::new());
                    description.set(String::new());
                    choices.reset();
                }
                Err(CallError::Unreachable) => problem.set(Some(t!(InboxNewTicketUnconfirmed))),
                Err(e) => problem.set(Some(e.message())),
            }
            sending.set(false);
        });
    };
    let markdown = Memo::new(move |_| caps.with(|c| c.markdown));
    let provider_name = move || store.ticket_provider().unwrap_or_default().source().label();
    let has_choices =
        move || caps.with(|c| c.moves_between_sprints() || c.assign.is_some() || c.set_priority);
    view! {
        <Show when=move || button && store.can_create_ticket()>
            <Button size=ControlSize::Small on_click=move |_| {
                from_pr.set(None);
                problem.set(None);
                open.set(true);
            }>
                {t!(InboxNewTicketButton)}
            </Button>
        </Show>
        <Dialog
            open=open
            title=t!(InboxNewTicketTitle)
            dismiss_disabled=Signal::derive(move || sending.get())
            footer=move || {
                view! {
                    <Button
                        disabled=Signal::derive(move || sending.get())
                        on_click=move |_| open.set(false)
                    >
                        {t!(InboxNewTicketCancel)}
                    </Button>
                    <Button
                        variant=ButtonStyle::BorderedProminent
                        disabled=Signal::derive(move || !ready())
                        on_click=create
                    >
                        {move || if sending.get() {
                            t!(InboxNewTicketCreating)
                        } else {
                            t!(InboxNewTicketCreate)
                        }}
                    </Button>
                }
            }
        >
            {move || problem.get().map(|message| view! {
                <p class="ui-hint ck-problem" role="alert">
                    {message} " " {t!(InboxNewTicketCheckBeforeRetry)}
                </p>
            })}
            <div class="ui-vstack ui-gap-12" inert=move || sending.get()>
                <p class="t-footnote t-secondary">
                    {move || t!(InboxNewTicketHint, provider = provider_name())}
                    {move || has_choices().then(|| format!(" {}", t!(InboxNewTicketHintOptional)))}
                </p>
                {move || from_pr.get().map(|pr| view! {
                    <p class="t-footnote t-secondary">{t!(InboxNewTicketFromPr, pr = pr.to_string())}</p>
                })}
                <Select
                    options=Signal::derive(move || projects.get())
                    value=project
                    label=t!(InboxNewTicketProject)
                    on_change=move |v: String| project.set(v)
                />
                <Show when=move || creation.with(|c| c.issue_types)>
                    <Select
                        options=Signal::derive(move || types.get())
                        value=issue_type
                        label=t!(InboxNewTicketType)
                        on_change=move |v: String| issue_type.set(v)
                        disabled=Signal::derive(move || types.with(Vec::is_empty))
                    />
                </Show>
                <Show when=move || creation.with(|c| c.repository)>
                    <TextField
                        label=t!(InboxNewTicketRepo)
                        value=repo
                        placeholder="acme/app"
                        hint=t!(InboxNewTicketRepoHint)
                        autocomplete="off"
                    />
                </Show>
                {move || {
                    view! {
                        <DraftSection
                            store=store
                            creation=creation.get()
                            fields=DraftFields {
                                project,
                                repo,
                                types,
                                issue_type,
                                title: summary,
                                description,
                            }
                        />
                    }
                }}
                <TextField label=t!(InboxNewTicketSummary) value=summary />
                {move || {
                    let label = if markdown.get() {
                        t!(InboxNewTicketDescriptionMarkdown)
                    } else {
                        t!(InboxNewTicketDescription)
                    };
                    view! { <Textarea value=description label=label /> }
                }}
                <Show when=move || creation.with(|c| c.initial_status)>
                    <Select
                        options=Signal::derive(move || {
                            std::iter::once((String::new(), t!(InboxNewTicketDefault)))
                                .chain(columns.get())
                                .collect::<Vec<_>>()
                        })
                        value=status
                        label=t!(InboxNewTicketColumn)
                        on_change=move |v: String| status.set(v)
                    />
                </Show>
                <ChoiceFields store=store caps=caps project=project repo=repo choices=choices />
                <Show when=move || creation.with(|c| c.required_fields)>
                    <RequiredFields required=required />
                </Show>
            </div>
        </Dialog>
    }
}

/// A provider that takes no new tickets: nothing is shown.
const NO_CREATION: Creation = Creation {
    issue_types: false,
    required_fields: false,
    repository: false,
    initial_status: false,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn project(key: &str, name: &str) -> TicketProject {
        TicketProject {
            key: key.into(),
            name: name.into(),
        }
    }

    #[test]
    fn the_providers_projects_come_with_the_known_ones_it_left_out() {
        let known = vec![("OLD".to_string(), "OLD".to_string())];
        let remote = [project("WEB", "Web"), project("BAU", "")];
        let list = offered(TicketProvider::Jira, known, &remote);
        let keys: Vec<&str> = list.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["BAU", "OLD", "WEB"]);
        assert_eq!(list[2].1, "WEB · Web");
    }

    #[test]
    fn a_known_project_the_provider_lists_keeps_the_providers_name() {
        let known = vec![("WEB".to_string(), "WEB".to_string())];
        let list = offered(TicketProvider::Jira, known, &[project("WEB", "Web")]);
        assert_eq!(list, [("WEB".to_string(), "WEB · Web".to_string())]);
    }
}

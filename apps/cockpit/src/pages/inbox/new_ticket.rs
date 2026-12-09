//! The dialog for a new Jira ticket: project, issue type, summary, description and the optional
//! fields of [`fields`]. Projects, issue types and sprints come from Jira (read only) when the
//! dialog opens; only the click on "Create" sends `Action::CreateTicket`, which Jira answers
//! before anything is booked.

use cockpit_core::api::TicketProject;
use cockpit_core::{NewTicket, TicketProvider};
use leptos::task::spawn_local;

use super::*;
use fields::{ChoiceFields, Choices};

mod fields;

mod required;
use required::{Required, RequiredFields};

pub mod preset;

fn project_label(p: &TicketProject) -> String {
    if p.name.is_empty() {
        p.key.clone()
    } else {
        format!("{} · {}", p.key, p.name)
    }
}

/// The button "New Jira ticket" with its dialog; no button without a Jira connection, or with
/// `button` off, where only [`preset::NewTicketRequest`] opens the dialog.
#[component]
pub fn NewJiraTicket(store: Store, #[prop(default = true)] button: bool) -> impl IntoView {
    let open = RwSignal::new(false);
    let projects = RwSignal::new(Vec::<(String, String)>::new());
    let types = RwSignal::new(Vec::<(String, String)>::new());
    let project = RwSignal::new(String::new());
    let issue_type = RwSignal::new(String::new());
    let summary = RwSignal::new(String::new());
    let description = RwSignal::new(String::new());
    let choices = Choices::new();
    let required = Required::new(open, project, issue_type);

    let request = preset::NewTicketRequest::of_app();
    Effect::new(move |_| {
        let Some(preset) = request.take() else { return };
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

    // The projects load the first time the dialog opens; the projects of the tickets already
    // there fill in if Jira's list fails.
    Effect::new(move |_| {
        if !open.get() || !projects.with_untracked(Vec::is_empty) {
            return;
        }
        let known: Vec<(String, String)> = store
            .ws
            .with_untracked(|w| w.projects())
            .into_iter()
            .map(|k| (k.clone(), k))
            .collect();
        projects.set(known);
        if project.get_untracked().is_empty() {
            let start = store.ws.with_untracked(|w| w.plan_project());
            project.set(start.unwrap_or_default());
        }
        spawn_local(async move {
            match server::fetch_ticket_projects().await {
                Ok(r) if r.active => {
                    let mut list: Vec<(String, String)> = r
                        .projects
                        .iter()
                        .map(|p| (p.key.clone(), project_label(p)))
                        .collect();
                    for known in projects.get_untracked() {
                        if !list.iter().any(|(k, _)| *k == known.0) {
                            list.push(known);
                        }
                    }
                    list.sort_by_key(|a| a.1.to_lowercase());
                    projects.set(list);
                }
                Ok(_) | Err(CallError::Unreachable) => {}
                Err(e) => store.notify(t!(InboxJiraProjectsFailed, message = e.message())),
            }
            if project.get_untracked().is_empty()
                && let Some((key, _)) = projects.get_untracked().first()
            {
                project.set(key.clone());
            }
        });
    });

    // The issue types follow the chosen project.
    Effect::new(move |_| {
        let p = project.get();
        if !open.get() || p.is_empty() {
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

    let ready = move || {
        !project.with(String::is_empty)
            && !issue_type.with(String::is_empty)
            && !summary.with(|s| s.trim().is_empty())
            && required.ready()
    };
    let create = move |_| {
        if !ready() {
            return;
        }
        let _ = store.dispatch(Action::CreateTicket(Box::new(NewTicket {
            provider: Some(TicketProvider::Jira),
            project: project.get_untracked(),
            issue_type: Some(issue_type.get_untracked()),
            title: summary.get_untracked(),
            description: description.get_untracked(),
            iteration: choices.sprint.get_untracked(),
            assignee: choices.assignee.get_untracked(),
            priority: choices.priority.get_untracked(),
            fields: required.fields(),
            ..NewTicket::default()
        })));
        required.clear();
        summary.set(String::new());
        description.set(String::new());
        choices.reset();
        open.set(false);
    };
    view! {
        <Show when=move || button && store.jira_connected()>
            <Button size=ControlSize::Small on_click=move |_| open.set(true)>
                {t!(InboxNewTicketButton)}
            </Button>
        </Show>
        <Dialog
            open=open
            title=t!(InboxNewTicketTitle)
            footer=move || {
                view! {
                    <Button on_click=move |_| open.set(false)>{t!(InboxNewTicketCancel)}</Button>
                    <Button
                        variant=ButtonStyle::BorderedProminent
                        disabled=Signal::derive(move || !ready())
                        on_click=create
                    >
                        {t!(InboxNewTicketCreate)}
                    </Button>
                }
            }
        >
            <div class="ui-vstack ui-gap-12">
                <p class="t-footnote t-secondary">{t!(InboxNewTicketHint)}</p>
                <Select
                    options=Signal::derive(move || projects.get())
                    value=project
                    label=t!(InboxNewTicketProject)
                    on_change=move |v: String| project.set(v)
                />
                <Select
                    options=Signal::derive(move || types.get())
                    value=issue_type
                    label=t!(InboxNewTicketType)
                    on_change=move |v: String| issue_type.set(v)
                    disabled=Signal::derive(move || types.with(Vec::is_empty))
                />
                <draft::JiraDraft
                    store=store
                    project=project
                    types=types
                    issue_type=issue_type
                    summary=summary
                    description=description
                />
                <TextField label=t!(InboxNewTicketSummary) value=summary />
                <Textarea value=description label=t!(InboxNewTicketDescription) />
                <ChoiceFields store=store project=project choices=choices />
                <RequiredFields required=required />
            </div>
        </Dialog>
    }
}

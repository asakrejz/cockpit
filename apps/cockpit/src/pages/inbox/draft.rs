//! "Write with the agent" in the dialog for a new ticket: the person describes a problem, the
//! agent proposes a text and the proposal fills the dialog. Creating stays the dialog's own
//! button.

use cockpit_core::{
    Creation, DraftKind, DraftState, DraftTarget, DraftText, TicketDraft, draft::MAX_PROBLEM,
};

use super::*;

/// A finished proposal and what it was written for.
#[derive(Clone)]
struct Proposal {
    target: DraftTarget,
    text: DraftText,
}

/// The fields of the dialog that the draft reads and fills.
#[derive(Clone, Copy)]
pub(super) struct DraftFields {
    pub project: RwSignal<String>,
    pub repo: RwSignal<String>,
    /// The issue types of the chosen project as `(value, label)`.
    pub types: RwSignal<Vec<(String, String)>>,
    pub issue_type: RwSignal<String>,
    pub title: RwSignal<String>,
    pub description: RwSignal<String>,
}

/// What a draft is written for, by what the provider takes a new ticket to be made of: a project
/// and its issue types, or a project and a repository. `None` while the dialog does not say
/// enough, or for a provider that has neither.
fn target_of(creation: Creation, f: DraftFields) -> Option<DraftTarget> {
    let project = f.project.get();
    if project.is_empty() {
        return None;
    }
    if creation.issue_types {
        let types = f.types.get();
        (!types.is_empty()).then(|| DraftTarget::Jira {
            project,
            issue_types: types.into_iter().map(|(name, _)| name).collect(),
        })
    } else if creation.repository {
        let repo = f.repo.get().trim().to_string();
        cockpit_core::repo_name_valid(&repo).then_some(DraftTarget::Project { project, repo })
    } else {
        None
    }
}

/// The kind of draft the dialog keeps (one per kind), by what the provider takes.
fn kind_of(creation: Creation) -> Option<DraftKind> {
    if creation.issue_types {
        Some(DraftKind::Jira)
    } else if creation.repository {
        Some(DraftKind::Project)
    } else {
        None
    }
}

/// "Write with the agent" in the dialog for a new ticket, wired to its fields; nothing for a
/// provider the agent cannot write a draft for.
#[component]
pub(super) fn DraftSection(store: Store, creation: Creation, fields: DraftFields) -> impl IntoView {
    let Some(kind) = kind_of(creation) else {
        return ().into_any();
    };
    let target = Signal::derive(move || target_of(creation, fields));
    let blank = Signal::derive(move || {
        fields.title.with(|t| t.trim().is_empty())
            && fields.description.with(|d| d.trim().is_empty())
    });
    let apply = move |p: Proposal| {
        match p.target {
            DraftTarget::Jira { project, .. } => {
                if fields.project.get_untracked() != project {
                    fields.project.set(project);
                }
            }
            DraftTarget::Project { project, repo } => {
                fields.project.set(project);
                fields.repo.set(repo);
            }
        }
        if !p.text.issue_type.is_empty() {
            fields.issue_type.set(p.text.issue_type);
        }
        fields.title.set(p.text.title);
        fields.description.set(p.text.description);
    };
    view! { <AgentDraft store=store kind=kind target=target blank=blank on_apply=apply /> }
        .into_any()
}

/// The section of the dialog; nothing while the agent is not ready.
#[component]
fn AgentDraft(
    store: Store,
    kind: DraftKind,
    /// What a new draft would be for; `None` while the dialog does not say enough.
    #[prop(into)]
    target: Signal<Option<DraftTarget>>,
    /// The dialog has neither title nor description: a proposal fills it right away.
    #[prop(into)]
    blank: Signal<bool>,
    #[prop(into)] on_apply: Callback<Proposal>,
) -> impl IntoView {
    let draft = Memo::new(move |_| store.ws.with(|w| w.ticket_draft(kind).cloned()));
    let problem = RwSignal::new(draft.get_untracked().map(|d| d.text).unwrap_or_default());
    // The draft this dialog took over (its key) and what it said.
    let taken = RwSignal::new(None::<(String, DraftText)>);
    let discard = move |key: String| {
        let _ = store.dispatch(Action::DiscardTicketDraft { draft: key });
    };
    // A proposal fills the dialog once, then the draft is used up.
    let take = move |d: TicketDraft| {
        let Some(text) = d.proposal().cloned() else {
            return;
        };
        taken.set(Some((d.key.clone(), text.clone())));
        on_apply.run(Proposal {
            target: d.target,
            text,
        });
        discard(d.key);
    };
    let is_taken = move |key: &str| taken.with(|t| t.as_ref().is_some_and(|(k, _)| k == key));
    Effect::new(move |_| {
        if let Some(d) = draft.get()
            && d.proposal().is_some()
            && blank.get_untracked()
            && taken.with_untracked(|t| t.as_ref().is_none_or(|(k, _)| *k != d.key))
        {
            take(d);
        }
    });

    let running =
        Memo::new(move |_| draft.with(|d| d.as_ref().is_some_and(TicketDraft::is_running)));
    // A proposal that waits because the dialog already holds a text.
    let waiting = move || {
        draft
            .get()
            .filter(|d| d.proposal().is_some() && !is_taken(&d.key))
    };
    let failure = move || {
        draft.with(|d| {
            d.as_ref()
                .filter(|d| d.state == DraftState::Failed)
                .and_then(|d| d.ended.as_ref())
                .map(|m| m.render(lang()))
        })
    };
    let progress = move || {
        draft.with(|d| {
            d.as_ref()
                .filter(|d| d.steps > 0)
                .map(|d| t!(InboxDraftStep, number = d.steps, text = d.progress.clone()))
        })
    };
    let ready = move || {
        target.with(Option::is_some)
            && problem.with(|p| !p.trim().is_empty() && p.chars().count() <= MAX_PROBLEM)
    };
    let start = move |_| {
        let Some(target) = target.get_untracked().filter(|_| ready()) else {
            return;
        };
        taken.set(None);
        let _ = store.dispatch(Action::StartTicketDraft {
            target,
            text: problem.get_untracked(),
            checkout: Default::default(),
        });
    };

    view! {
        <Show when=move || store.agent_ready()>
            <div class="ui-vstack ui-gap-8">
                <span class="t-headline">{t!(InboxDraftTitle)}</span>
                <p class="t-footnote t-secondary">{t!(InboxDraftHint)}</p>
                <Show
                    when=move || !running.get()
                    fallback=move || {
                        view! {
                            <p class="t-subheadline" role="status">{t!(InboxDraftRunning)}</p>
                            <p class="t-footnote t-secondary">{progress}</p>
                            <div class="ui-hstack ui-gap-8">
                                <Button
                                    size=ControlSize::Small
                                    on_click=move |_| {
                                        if let Some(d) = draft.get_untracked() {
                                            discard(d.key);
                                        }
                                    }
                                >
                                    {t!(InboxDraftCancel)}
                                </Button>
                            </div>
                        }
                    }
                >
                    <Textarea
                        value=problem
                        label=t!(InboxDraftProblem)
                        placeholder=t!(InboxDraftPlaceholder)
                    />
                    <div class="ui-hstack ui-gap-8">
                        <Button
                            size=ControlSize::Small
                            disabled=Signal::derive(move || !ready())
                            on_click=start
                        >
                            {t!(InboxDraftStart)}
                        </Button>
                    </div>
                </Show>
                {move || {
                    failure()
                        .map(|reason| {
                            view! {
                                <StatusBanner
                                    tone=BannerTone::Warning
                                    title=t!(InboxDraftFailed)
                                    text=reason
                                />
                            }
                        })
                }}
                {move || {
                    waiting()
                        .map(|d| {
                            let key = d.key.clone();
                            view! {
                                <p class="t-footnote" role="status">{t!(InboxDraftReady)}</p>
                                <div class="ui-hstack ui-gap-8">
                                    <Button size=ControlSize::Small on_click=move |_| take(d.clone())>
                                        {t!(InboxDraftUse)}
                                    </Button>
                                    <Button size=ControlSize::Small on_click=move |_| discard(key.clone())>
                                        {t!(InboxDraftDiscard)}
                                    </Button>
                                </div>
                            }
                        })
                }}
                {move || {
                    taken
                        .get()
                        .map(|(_, text)| {
                            view! {
                                <p class="t-footnote" role="status">{t!(InboxDraftFilled)}</p>
                                {text
                                    .priority
                                    .map(|p| {
                                        let priority = p.name_msg().render(lang());
                                        view! {
                                            <p class="t-footnote t-secondary">
                                                {t!(InboxDraftPriority, priority = priority)}
                                            </p>
                                        }
                                    })}
                            }
                        })
                }}
            </div>
        </Show>
    }
}

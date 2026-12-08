//! "Write with the agent" in the dialogs for a new ticket and a new issue: the person describes a
//! problem, the agent proposes a text and the proposal fills the dialog. Creating stays the
//! dialog's own button.

use cockpit_core::{
    DraftKind, DraftState, DraftTarget, DraftText, TicketDraft, draft::MAX_PROBLEM,
};

use super::*;

/// A finished proposal and what it was written for.
#[derive(Clone)]
struct Proposal {
    target: DraftTarget,
    text: DraftText,
}

/// The section of the dialog for a new Jira ticket, wired to its fields.
#[component]
pub(super) fn JiraDraft(
    store: Store,
    project: RwSignal<String>,
    /// The issue types of the chosen project as `(value, label)`.
    types: RwSignal<Vec<(String, String)>>,
    issue_type: RwSignal<String>,
    summary: RwSignal<String>,
    description: RwSignal<String>,
) -> impl IntoView {
    let target = Signal::derive(move || {
        let (project, types) = (project.get(), types.get());
        (!project.is_empty() && !types.is_empty()).then(|| DraftTarget::Jira {
            project,
            issue_types: types.into_iter().map(|(name, _)| name).collect(),
        })
    });
    let blank = Signal::derive(move || {
        summary.with(|s| s.trim().is_empty()) && description.with(|d| d.trim().is_empty())
    });
    let apply = move |p: Proposal| {
        if let DraftTarget::Jira { project: key, .. } = p.target
            && project.get_untracked() != key
        {
            project.set(key);
        }
        if !p.text.issue_type.is_empty() {
            issue_type.set(p.text.issue_type);
        }
        summary.set(p.text.title);
        description.set(p.text.description);
    };
    view! { <AgentDraft store=store kind=DraftKind::Jira target=target blank=blank on_apply=apply /> }
}

/// The section of the dialog for a new issue of a GitHub project, wired to its fields.
#[component]
pub(super) fn IssueDraft(
    store: Store,
    project: RwSignal<String>,
    repo: RwSignal<String>,
    title: RwSignal<String>,
    body: RwSignal<String>,
) -> impl IntoView {
    let target = Signal::derive(move || {
        let (project, repo) = (project.get(), repo.get().trim().to_string());
        (!project.is_empty() && cockpit_core::repo_name_valid(&repo))
            .then_some(DraftTarget::Project { project, repo })
    });
    let blank = Signal::derive(move || {
        title.with(|t| t.trim().is_empty()) && body.with(|b| b.trim().is_empty())
    });
    let apply = move |p: Proposal| {
        if let DraftTarget::Project {
            project: id,
            repo: name,
        } = p.target
        {
            project.set(id);
            repo.set(name);
        }
        title.set(p.text.title);
        body.set(p.text.description);
    };
    view! { <AgentDraft store=store kind=DraftKind::Project target=target blank=blank on_apply=apply /> }
}

/// The section of one dialog; nothing while the agent is not ready.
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

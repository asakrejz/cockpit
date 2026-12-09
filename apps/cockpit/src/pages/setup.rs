//! Setup: a guided assistant in six steps – container, Jira, GitHub, model access,
//! optional live update (webhooks) and a summary. Every step can be skipped and caught up on later.
//!
//! Keys (client secrets, tokens, the key of the model endpoint) go into password fields, once,
//! to the local server, which stores them. The browser keeps them nowhere (no `localStorage`, no
//! address), and the server never sends them back.

mod auth_method;
mod branch_pattern;
mod build_log;
mod container;
mod done;
mod fields;
mod github;
mod jira;
mod live;
mod model;
mod openproject;
mod optional;
mod projects;
mod repo_picker;
mod source;
pub(crate) use fields::{Feedback, Message, error_text};

use cockpit_core::setup::{Snapshot, Step, first_open_step, summary};
use feature_ui::*;
use leptos::prelude::*;

use crate::route::Route;
use crate::store::{navigate, use_store};
use container::ContainerStep;
use done::DoneStep;
use fields::Context;
use github::GitHubStep;
use jira::JiraStep;
use live::LiveStep;
use model::ModelStep;
use openproject::OpenProjectStep;
use projects::ProjectsStep;
use source::SourceStep;

/// The compact step header: "Step 3 of 6 · GitHub" and a progress bar. Only the steps that apply
/// to the current choice count; they are numbered consecutively.
#[component]
fn StepHeader(
    #[prop(into)] current: Signal<Step>,
    #[prop(into)] from: Signal<cockpit_core::TicketProvider>,
) -> impl IntoView {
    let number = move || current.get().number(from.get()).unwrap_or(1);
    let total = move || Step::count(from.get());
    view! {
        <div class="ui-wizard__head">
            <p class="t-headline">
                {move || {
                    t!(
                        SetupStepOf,
                        number = number().to_string(),
                        total = total().to_string(),
                        name = fields::step_label(current.get())
                    )
                }}
            </p>
            {move || view! { <Progress value=number() max=total() label=t!(SetupProgress) /> }}
        </div>
    }
}

/// The list of the shown steps for wide screens. Every step jumps there; the current one has
/// `aria-current`, earlier ones count as done.
#[component]
fn StepList(
    #[prop(into)] current: Signal<Step>,
    #[prop(into)] from: Signal<cockpit_core::TicketProvider>,
    jump: Callback<Step>,
) -> impl IntoView {
    view! {
        <nav aria-label=move || t!(SetupStepsList)>
            <ol class="ui-wizard__list">
                {Step::ALL
                    .iter()
                    .map(|step| {
                        let step = *step;
                        view! {
                            <Show when=move || step.shown(from.get())>
                                <li
                                    class="ui-wizard__item"
                                    aria-current=move || (current.get() == step).then_some("step")
                                    data-done=move || {
                                        (step.number(from.get()) < current.get().number(from.get()))
                                            .then_some("")
                                    }
                                >
                                    <button
                                        type="button"
                                        class="ui-wizard__button"
                                        on:click=move |_| jump.run(step)
                                    >
                                        <span class="ui-steps__no">
                                            {move || step.number(from.get())}
                                        </span>
                                        {fields::step_label(step)}
                                    </button>
                                </li>
                            </Show>
                        }
                    })
                    .collect_view()}
            </ol>
        </nav>
    }
}

#[component]
pub fn SetupPage() -> impl IntoView {
    let store = use_store();
    // Every visit asks anew: a lot can have happened between two visits.
    let ctx = Context::create(store);
    let step = RwSignal::new(Step::Container);
    // The step is part of the address (`#/setup/jira`), so it survives a reload of the page and
    // the back button works. Without a step in the address the assistant opens at the first step
    // that is not done yet (see below), once.
    let route_step = Signal::derive(move || match store.route.get() {
        Route::SetupStep(s) => Some(s),
        _ => None,
    });
    let ready = RwSignal::new(route_step.get_untracked().is_some());
    if let Some(s) = route_step.get_untracked() {
        step.set(s);
    }
    // Address -> step (back button, links from other pages).
    Effect::new(move |_| {
        if let Some(s) = route_step.get() {
            if step.get_untracked() != s {
                step.set(s);
            }
            // `set` notifies even when the value is unchanged, which would rebuild the shown step.
            if !ready.get_untracked() {
                ready.set(true);
            }
        }
    });
    // Step -> address.
    Effect::new(move |_| {
        let s = step.get();
        if ready.get() && route_step.get_untracked() != Some(s) {
            navigate(&Route::SetupStep(s));
        }
    });
    // Without a step in the address: wait for the state of the server, then pick the first open step.
    Effect::new(move |_| {
        if ready.get_untracked() || !ctx.ready.get() {
            return;
        }
        let Some(health) = store.health.get() else {
            return;
        };
        let lines = summary(&Snapshot {
            setup: ctx.setup.get_untracked(),
            jira: health.sign_in.jira.clone(),
            github: health.sign_in.github.clone(),
            openproject: health.tickets.provider == cockpit_core::TicketProvider::OpenProject
                && health.tickets.connected,
            endpoint: health.endpoint.clone(),
            container: health.container.clone(),
            agent: health.agent.clone(),
            check: None,
            github_access: None,
        });
        // The address effect above takes the step over from here.
        store.replace_route(&Route::SetupStep(first_open_step(&lines)));
    });

    let from = Signal::derive(move || ctx.setup.with(|s| s.ticket_provider));
    let next_step = move |_| {
        if let Some(n) = step.get_untracked().next_for(from.get_untracked()) {
            step.set(n);
        }
    };
    let back = move |_| {
        if let Some(v) = step.get_untracked().previous_for(from.get_untracked()) {
            step.set(v);
        }
    };
    let jump = Callback::new(move |s: Step| step.set(s));

    view! {
        <div class="ck-setup">
            <Container>
              <div class="ui-wizard">
                <div class="ui-wizard__layout">
                <aside class="ui-wizard__side">
                    <StepList current=step from=from jump=jump />
                </aside>
                <div class="ui-wizard__main">
                <VStack class="ck-setup-flow">
                    <VStack class="ui-gap-10">
                        <HStack class="ui-gap-10">
                            <span class="ui-icon-tint">
                                <Icon path=icons::BRAND size=26 />
                            </span>
                            <span class="t-title3 t-bold">"Cockpit"</span>
                            <Badge variant=BadgeVariant::Neutral>{t!(SetupBadgeLocal)}</Badge>
                        </HStack>
                        <crate::language::LanguageSwitch />
                        <h1 class="t-display">{t!(SetupTitle)}</h1>
                        <p class="t-title3 t-secondary">{t!(SetupIntro)}</p>
                    </VStack>

                    <StepHeader current=step from=from />

                    <p class="t-body">{move || fields::step_intro(step.get())}</p>

                    {move || {
                        if !ready.get() {
                            return view! { <Skeleton rows=3 label=t!(SetupLoading) /> }.into_any();
                        }
                        match step.get() {
                        Step::Container => view! { <ContainerStep ctx=ctx /> }.into_any(),
                        Step::Source => view! { <SourceStep ctx=ctx /> }.into_any(),
                        Step::Jira => view! { <JiraStep ctx=ctx /> }.into_any(),
                        Step::OpenProject => view! { <OpenProjectStep ctx=ctx /> }.into_any(),
                        Step::GitHub => view! { <GitHubStep ctx=ctx /> }.into_any(),
                        Step::Projects => view! { <ProjectsStep ctx=ctx /> }.into_any(),
                        Step::Model => view! { <ModelStep ctx=ctx /> }.into_any(),
                        Step::Live => view! { <LiveStep ctx=ctx /> }.into_any(),
                        Step::Done => {
                            view! { <DoneStep ctx=ctx to_step=jump /> }.into_any()
                        }
                        }
                    }}

                    <HStack class="ui-justify-between">
                        <Button
                            disabled=Signal::derive(move || step.get().previous_for(from.get()).is_none())
                            on_click=back
                        >
                            {t!(SetupBack)}
                        </Button>
                        {move || {
                            step
                                .get()
                                .next_for(from.get())
                                .map(|_| {
                                    view! {
                                        <HStack class="ui-gap-12">
                                            <Button variant=ButtonStyle::Borderless on_click=next_step>
                                                {t!(SetupSkip)}
                                            </Button>
                                            <Button variant=ButtonStyle::GlassProminent on_click=next_step>
                                                {t!(SetupNext)}
                                            </Button>
                                        </HStack>
                                    }
                                })
                        }}
                    </HStack>
                </VStack>
                </div>
                </div>
              </div>
            </Container>
        </div>
    }
}

//! Step „Tickets“: which ticket provider the tickets come from. The assistant then shows only the
//! steps of that choice, and the step lists what Cockpit can do with the provider (its
//! [`Capabilities`]). Saved at once (`[tickets] provider`).

use cockpit_core::api::ConfigChange;
use cockpit_core::{Capabilities, TicketProvider};
use feature_ui::*;
use leptos::prelude::*;

use super::fields::{Context, Feedback, Intro, Message, Section, config_save};

/// What Cockpit can do with a provider, as short texts, from what its capabilities say.
fn features(c: Capabilities) -> Vec<String> {
    [
        (c.create.is_some(), t!(SetupSourceFeatureCreate)),
        (c.moves_between_sprints(), t!(SetupSourceFeatureSprints)),
        (c.assign.is_some(), t!(SetupSourceFeatureAssign)),
        (c.set_priority, t!(SetupSourceFeaturePriority)),
        (c.edit_labels, t!(SetupSourceFeatureLabels)),
        (c.close_reopen, t!(SetupSourceFeatureClose)),
        (c.project_fields, t!(SetupSourceFeatureFields)),
        (c.attachments, t!(SetupSourceFeatureAttachments)),
        (c.markdown, t!(SetupSourceFeatureMarkdown)),
    ]
    .into_iter()
    .filter_map(|(offered, text)| offered.then_some(text))
    .collect()
}

#[component]
pub fn SourceStep(ctx: Context) -> impl IntoView {
    let feedback: Feedback = RwSignal::new(None);
    let current = Signal::derive(move || ctx.setup.with(|s| s.ticket_provider));
    let choose = move |from: TicketProvider| {
        if current.get_untracked() == from {
            return;
        }
        config_save(
            ctx,
            ConfigChange {
                ticket_provider: Some(from),
                ..Default::default()
            },
            feedback,
            t!(SetupSourceSaved),
            || {},
        );
    };
    let hint = move || match current.get() {
        TicketProvider::Jira => t!(SetupSourceJiraHint),
        TicketProvider::GitHubProjects => t!(SetupSourceProjectsHint),
        TicketProvider::OpenProject => t!(SetupSourceOpenprojectHint),
    };
    let choices = [
        (TicketProvider::Jira, t!(SetupSourceJira)),
        (TicketProvider::GitHubProjects, t!(SetupSourceProjects)),
        (TicketProvider::OpenProject, t!(SetupSourceOpenproject)),
    ];
    let buttons = choices
        .into_iter()
        .map(|(from, label)| {
            view! {
                <button
                    type="button"
                    aria-pressed=move || (current.get() == from).to_string()
                    on:click=move |_| choose(from)
                >
                    {label}
                </button>
            }
        })
        .collect_view();
    view! {
        <VStack class="ui-gap-20">
            <Intro title=t!(SetupSourceTitle)>
                <p>{t!(SetupSourceIntro)}</p>
            </Intro>
            <Section title=t!(SetupSourceLabel)>
                <div
                    class="ui-segmented ui-segmented--fill"
                    role="group"
                    aria-label=t!(SetupSourceLabel)
                >
                    {buttons}
                </div>
                <p class="t-footnote t-secondary">{hint}</p>
                <p class="t-footnote">
                    {move || t!(SetupSourceFeatures, provider = current.get().source().label())}
                </p>
                <ul class="ck-field__list">
                    {move || {
                        features(current.get().capabilities())
                            .into_iter()
                            .map(|f| view! { <li><Badge variant=BadgeVariant::Neutral>{f}</Badge></li> })
                            .collect_view()
                    }}
                </ul>
                <Message feedback=feedback />
            </Section>
        </VStack>
    }
}

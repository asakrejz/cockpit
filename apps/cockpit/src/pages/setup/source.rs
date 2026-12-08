//! Step „Tickets“: where the tickets come from, Jira or GitHub Projects. The assistant then shows
//! only the steps of that choice. Saved at once (`[tickets] provider`).

use cockpit_core::TicketProvider;
use cockpit_core::api::ConfigChange;
use feature_ui::*;
use leptos::prelude::*;

use super::fields::{Context, Feedback, Intro, Message, Section, config_save};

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
            t!(SetupProjectsFromSaved),
            || {},
        );
    };
    let hint = move || match current.get() {
        TicketProvider::Jira => t!(SetupProjectsSourceJiraHint),
        TicketProvider::GitHubProjects => t!(SetupProjectsSourceProjectsHint),
    };
    let choices = [
        (TicketProvider::Jira, t!(SetupProjectsFromJira)),
        (
            TicketProvider::GitHubProjects,
            t!(SetupProjectsFromProjects),
        ),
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
            <Intro title=t!(SetupProjectsSourceTitle)>
                <p>{t!(SetupProjectsSourceIntro)}</p>
            </Intro>
            <Section title=t!(SetupProjectsFromLabel)>
                <div
                    class="ui-segmented ui-segmented--fill"
                    role="group"
                    aria-label=t!(SetupProjectsFromLabel)
                >
                    {buttons}
                </div>
                <p class="t-footnote t-secondary">{hint}</p>
                <Message feedback=feedback />
            </Section>
        </VStack>
    }
}

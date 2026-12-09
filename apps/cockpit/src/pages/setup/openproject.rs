//! Step: connect OpenProject – address, API key, the projects to read and a connection test.

use cockpit_core::TicketProvider;
use cockpit_core::api::{ConfigChange, OpenProjectCheck, OpenProjectInput};
use feature_ui::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

use super::fields::{Context, Feedback, Intro, KeyField, Message, Section, config_save};
use crate::server;

/// The identifiers from the input field: separated by commas or blanks, without empty entries.
fn projects_of(text: &str) -> Vec<String> {
    text.split([',', ';', ' '])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

#[component]
pub fn OpenProjectStep(ctx: Context) -> impl IntoView {
    let url = RwSignal::new(String::new());
    let projects = RwSignal::new(String::new());
    // Fill the fields from the server as long as they are still empty.
    Effect::new(move |_| {
        let (saved_url, saved_projects) = ctx
            .setup
            .with(|s| (s.openproject.url.clone(), s.openproject.projects.join(", ")));
        if url.get_untracked().is_empty() && !saved_url.is_empty() {
            url.set(saved_url);
        }
        if projects.get_untracked().is_empty() && !saved_projects.is_empty() {
            projects.set(saved_projects);
        }
    });
    let back: Feedback = RwSignal::new(None);
    let result: RwSignal<Option<OpenProjectCheck>> = RwSignal::new(None);
    let running = RwSignal::new(false);
    // If saving fails, the test does not run: release the button again.
    Effect::new(move |_| {
        if back.with(|r| r.as_ref().is_some_and(|(ok, _)| !ok)) {
            running.set(false);
        }
    });
    let connected = move || {
        ctx.store.health.with(|h| {
            h.as_ref().is_some_and(|h| {
                h.tickets.provider == TicketProvider::OpenProject && h.tickets.connected
            })
        })
    };

    let check = move |_| {
        result.set(None);
        back.set(None);
        let address = url.get_untracked().trim().to_string();
        if address.is_empty() {
            back.set(Some((false, t!(SetupOpenprojectAddressMissing))));
            return;
        }
        running.set(true);
        // First secure address and projects, then the test (read only).
        config_save(
            ctx,
            ConfigChange {
                openproject: Some(OpenProjectInput {
                    url: Some(address),
                    projects: Some(projects_of(&projects.get_untracked())),
                }),
                ..Default::default()
            },
            back,
            t!(SetupOpenprojectAddressSaved),
            move || {
                spawn_local(async move {
                    match server::post_openproject_check().await {
                        Ok(p) => result.set(Some(p)),
                        Err(e) => result.set(Some(OpenProjectCheck {
                            ok: false,
                            cause: cockpit_core::api::JiraCause::Other,
                            message: cockpit_i18n::Msg::raw(e.message()),
                            name: None,
                        })),
                    }
                    ctx.reload();
                    running.set(false);
                });
            },
        );
    };

    view! {
        <VStack class="ui-gap-12">
            <Intro title=t!(SetupOpenprojectTitle)>
                <p>{t!(SetupOpenprojectIntro)}</p>
                <p>
                    <strong>{t!(SetupOpenprojectGoodToKnow)}</strong>
                    " "
                    {t!(SetupOpenprojectGoodToKnowText)}
                </p>
            </Intro>
            <Section title=t!(SetupOpenprojectAddressTitle)>
                <TextField
                    label=t!(SetupOpenprojectAddressLabel)
                    value=url
                    placeholder=t!(SetupOpenprojectAddressPlaceholder)
                    hint=t!(SetupOpenprojectAddressHint)
                    autocomplete="off"
                />
            </Section>
            <Section title=t!(SetupOpenprojectKeyTitle)>
                <ol class="ui-instructions">
                    <li>{t!(SetupOpenprojectKeyStep1)}</li>
                    <li>{t!(SetupOpenprojectKeyStep2)}</li>
                    <li>{t!(SetupOpenprojectKeyStep3)}</li>
                </ol>
                <KeyField
                    ctx=ctx
                    name="openproject"
                    label=t!(SetupOpenprojectKeyLabel)
                    hint=t!(SetupOpenprojectKeyHint)
                />
            </Section>
            <Section title=t!(SetupOpenprojectProjectsTitle)>
                <TextField
                    label=t!(SetupOpenprojectProjectsLabel)
                    value=projects
                    hint=t!(SetupOpenprojectProjectsHint)
                    autocomplete="off"
                />
            </Section>
            <Section title=t!(SetupOpenprojectCheckTitle)>
                <p class="t-subheadline t-secondary">{t!(SetupOpenprojectCheckText)}</p>
                <HStack class="ui-gap-12">
                    <Button variant=ButtonStyle::GlassProminent disabled=running on_click=check>
                        {t!(SetupOpenprojectCheckButton)}
                    </Button>
                    <Status tone=Signal::derive(move || {
                        if connected() { StatusTone::Green } else { StatusTone::Gray }
                    })>
                        {move || {
                            if connected() {
                                t!(SetupOpenprojectConnected)
                            } else {
                                t!(SetupOpenprojectNotChecked)
                            }
                        }}
                    </Status>
                </HStack>
                <Message feedback=back />
                {move || {
                    result
                        .get()
                        .map(|p| {
                            view! {
                                <p
                                    class="ui-hint"
                                    class:ck-problem=!p.ok
                                    role=if p.ok { "status" } else { "alert" }
                                >
                                    {if p.ok { "✓ " } else { "" }}
                                    {p.message.render(lang())}
                                </p>
                            }
                        })
                }}
            </Section>
        </VStack>
    }
}

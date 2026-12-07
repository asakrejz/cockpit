//! Sign-in via OAuth on the page "Setup": sign in and disconnect.
//! The browser sees neither tokens nor secrets: "Sign in with …" is a navigation to `/api/oauth/…/start`.

use cockpit_core::api::{ClientInput, ConfigChange};
use cockpit_core::{AuthKind, ServiceStatus};
use feature_ui::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::server::{self, CallError};
use crate::store::use_store;
use crate::view::setup_tone;

/// Brand name (not translated).
const ATLASSIAN: &str = "Atlassian";

/// Which service: address in the backend, name, command for the client secret.
#[derive(Clone, Copy)]
pub enum Service {
    GitHub,
    Atlassian,
}

impl Service {
    fn id(self) -> &'static str {
        match self {
            Service::GitHub => "github",
            Service::Atlassian => "atlassian",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Service::GitHub => "GitHub",
            Service::Atlassian => ATLASSIAN,
        }
    }

    /// Name of the client secret.
    fn secret(self) -> &'static str {
        match self {
            Service::GitHub => "github-oauth",
            Service::Atlassian => "atlassian-oauth",
        }
    }

    /// The change that removes the client ID from `config.toml`.
    fn forget_client_id(self) -> ConfigChange {
        let empty = Some(ClientInput::default());
        match self {
            Service::GitHub => ConfigChange {
                github_oauth: empty,
                ..Default::default()
            },
            Service::Atlassian => ConfigChange {
                atlassian: empty,
                ..Default::default()
            },
        }
    }

    fn pick(self, services: &server::Services) -> ServiceStatus {
        match self {
            Service::GitHub => services.github.clone(),
            Service::Atlassian => services.jira.clone(),
        }
    }
}

/// Removes the OAuth app of the service: the client ID (`PUT /api/config`) and the client secret
/// (`DELETE /api/secrets/{name}`). A sign-in must be disconnected first, since it needs the client secret
/// to be revoked.
pub async fn forget_client(service: Service) -> Result<(), CallError> {
    server::put_config(&service.forget_client_id()).await?;
    server::delete_key(service.secret()).await?;
    Ok(())
}

#[component]
pub fn OAuthCard(
    service: Service,
    /// Called as soon as the server reports the connection as established.
    #[prop(into)]
    on_connected: Callback<()>,
    /// Called after a successful disconnect.
    #[prop(into)]
    on_disconnected: Callback<()>,
) -> impl IntoView {
    let store = use_store();
    let status = RwSignal::new(None::<ServiceStatus>);

    // The card can be disposed while a request is still open (the person leaves the step, or the
    // parent rebuilds the card), so everything after an `await` uses the `try_` variants.
    let load = move || {
        spawn_local(async move {
            if let Ok(services) = server::fetch_services().await {
                let s = service.pick(&services);
                if s.connected {
                    on_connected.try_run(());
                }
                status.try_set(Some(s));
            }
        });
    };
    load();

    // Disconnecting can also forget the app (client ID and secret) – off by default.
    let forget = RwSignal::new(false);
    let disconnect = move |_| {
        let forget_too = forget.get_untracked();
        spawn_local(async move {
            match server::post_revoke(service.id()).await {
                Ok(answer) => {
                    let mut hint = answer.hint.map(|h| h.render(lang_untracked()));
                    if forget_too {
                        match forget_client(service).await {
                            Ok(()) => {
                                forget.try_set(false);
                                hint = Some(t!(OauthDisconnectedForgot, service = service.name()));
                            }
                            Err(e) => hint = Some(e.message()),
                        }
                    }
                    on_disconnected.try_run(());
                    store.notify(
                        hint.unwrap_or_else(|| t!(OauthDisconnectedNote, service = service.name())),
                    );
                    if let Ok(services) = server::fetch_services().await {
                        status.try_set(Some(service.pick(&services)));
                    }
                }
                Err(CallError::Unreachable) => store.notify(t!(OauthServerUnreachable)),
                Err(e) => store.notify(e.message()),
            }
        });
    };

    view! {
        {move || {
            {
                {
                    let s = status.get().unwrap_or_default();
                    let (tone, text) = s.summary(service.name());
                    let oauth = s.kind == AuthKind::OAuth;
                    let possible = s.oauth_possible;
                    let login_label = t!(OauthSignIn, service = service.name());
                    let hint = t!(OauthNeedClient);
                    view! {
                        <Card>
                            <CardBody class="ui-card__body--loose">
                                <HStack class="ui-justify-between">
                                    <span class="t-headline">{t!(OauthSignInTo, service = service.name())}</span>
                                    <Status tone=setup_tone(tone)>{text.render(lang())}</Status>
                                </HStack>
                                <HStack class="ui-gap-12">
                                    {(!oauth)
                                        .then(|| {
                                            view! {
                                                <Button
                                                    variant=ButtonStyle::GlassProminent
                                                    href=format!("/api/oauth/{}/start", service.id())
                                                >
                                                    {login_label}
                                                </Button>
                                            }
                                        })}
                                    {oauth
                                        .then(|| {
                                            view! {
                                                <Button destructive=true on_click=disconnect>
                                                    {t!(OauthDisconnect)}
                                                </Button>
                                            }
                                        })}
                                </HStack>
                                {oauth
                                    .then(|| {
                                        view! {
                                            <HStack class="ui-gap-8">
                                                <Toggle
                                                    checked=forget
                                                    aria_label=t!(OauthForget)
                                                />
                                                <span class="t-footnote t-secondary">
                                                    {t!(OauthForget)}
                                                </span>
                                            </HStack>
                                        }
                                    })}
                                {(!possible && !oauth)
                                    .then(|| view! { <p class="t-footnote t-secondary">{hint}</p> })}
                            </CardBody>
                        </Card>
                    }
                }
            }
        }}
    }
}

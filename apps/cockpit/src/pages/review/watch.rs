//! Watching repos from the Reviews list. Without a list the sync finds only the pull requests I am
//! involved in (in every repo I can see); a watched repo is loaded completely, with all its open
//! pull requests (`[github] repos`, written with `PUT /api/config`).
//!
//! Under the list a hint names the repos of the list that are not watched; the dialog offers them
//! first, then every repo the access can see and a field for a repo by hand.

use cockpit_core::api::{ConfigChange, GitHubAccess, GitHubInput, GitHubRepoList};
use cockpit_core::setup::{repo_summary, repos_read};
use feature_ui::*;
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::pages::setup::{Feedback, Message, error_text};
use crate::repo_list::{RepoEntry, RepoList, RepoSearch};
use crate::server;
use crate::store::Store;

/// The repos of the list that are not watched; empty until the access report has arrived.
pub(super) fn unwatched(
    store: Store,
    access: RwSignal<Option<GitHubAccess>>,
) -> Signal<Vec<String>> {
    Signal::derive(move || {
        access.with(|a| match a {
            Some(a) if a.connected => store.ws.with(|w| w.review_repos_unwatched(&a.watched)),
            _ => Vec::new(),
        })
    })
}

/// The hint under the list: which repos show only my pull requests, and the way to watch them.
pub(super) fn watch_hint(unwatched: Signal<Vec<String>>, open: RwSignal<bool>) -> impl IntoView {
    move || {
        let list = unwatched.get();
        let text = match list.as_slice() {
            [] => return None,
            [repo] => t!(ReviewWatchHintRepo, repo = repo.as_str()),
            many => t!(ReviewWatchHintRepos, n = many.len()),
        };
        Some(view! {
            <div class="ui-vstack ui-gap-8 ck-empty">
                <p class="t-footnote t-secondary">{text} " " {t!(ReviewWatchHintHow)}</p>
                <div>
                    <Button size=ControlSize::Small on_click=move |_| open.set(true)>
                        {t!(ReviewWatchOpen)}
                    </Button>
                </div>
            </div>
        })
    }
}

/// The dialog. It starts from the stored list every time it opens; "Save" writes the choice.
/// `on_saved` runs after a successful save (to ask the server again which repos are watched).
pub(super) fn watch_dialog(
    open: RwSignal<bool>,
    unwatched: Signal<Vec<String>>,
    on_saved: Callback<()>,
) -> impl IntoView {
    let chosen: RwSignal<Vec<String>> = RwSignal::new(Vec::new());
    let list: RwSignal<Option<GitHubRepoList>> = RwSignal::new(None);
    let loading = RwSignal::new(false);
    let list_error: Feedback = RwSignal::new(None);
    let feedback: Feedback = RwSignal::new(None);
    let manual = RwSignal::new(String::new());
    let manual_feedback: Feedback = RwSignal::new(None);
    // The repos of the list that were not watched when the dialog opened: they stay offered
    // while the person ticks them.
    let offered: RwSignal<Vec<String>> = RwSignal::new(Vec::new());

    let load = move || {
        loading.set(true);
        list_error.set(None);
        spawn_local(async move {
            match server::fetch_github_repos().await {
                Ok(l) => list.set(Some(l)),
                Err(e) => {
                    list.set(None);
                    list_error.set(Some((false, error_text(&e))));
                }
            }
            loading.set(false);
        });
    };
    // Every opening starts from what is stored, and loads the repos the access can see.
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        offered.set(unwatched.get_untracked());
        chosen.set(Vec::new());
        feedback.set(None);
        manual.set(String::new());
        manual_feedback.set(None);
        spawn_local(async move {
            if let Ok(setup) = server::fetch_setup().await {
                chosen.set(setup.github_repos);
            }
        });
        if list.with_untracked(Option::is_none) {
            load();
        }
    });

    let toggle = move |name: String| {
        chosen.update(|c| {
            if let Some(i) = c.iter().position(|r| r.eq_ignore_ascii_case(&name)) {
                c.remove(i);
            } else {
                c.push(name);
            }
        });
    };
    let mine = RepoSearch::new(Signal::derive(move || {
        offered
            .get()
            .into_iter()
            .map(|repo| RepoEntry {
                repo,
                detail: String::new(),
            })
            .collect::<Vec<_>>()
    }));
    let all = RepoSearch::new(Memo::new(move |_| {
        list.with(|l| {
            l.as_ref()
                .map(|l| {
                    l.repos
                        .iter()
                        .map(|r| RepoEntry::from_github(r, false))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
    }));

    let add_manual = move |_| match repos_read(&manual.get_untracked()) {
        Ok(names) if names.is_empty() => {
            manual_feedback.set(Some((false, t!(SetupReposEnterRepo))));
        }
        Ok(names) => {
            chosen.update(|c| {
                for n in names {
                    if !c.iter().any(|r| r.eq_ignore_ascii_case(&n)) {
                        c.push(n);
                    }
                }
            });
            manual.set(String::new());
            manual_feedback.set(None);
        }
        Err(m) => manual_feedback.set(Some((false, m.render(lang_untracked())))),
    };

    let save = move |_| {
        let repos = chosen.get_untracked();
        let none = repos.is_empty();
        feedback.set(None);
        let change = ConfigChange {
            github: Some(GitHubInput { repos }),
            ..Default::default()
        };
        spawn_local(async move {
            match server::put_config(&change).await {
                Ok(_) => {
                    feedback.set(Some((
                        true,
                        if none {
                            t!(ReviewWatchNoneLeft)
                        } else {
                            t!(ReviewWatchSaved)
                        },
                    )));
                    on_saved.run(());
                }
                Err(e) => feedback.set(Some((false, error_text(&e)))),
            }
        });
    };

    let footer = move || {
        view! {
            <Button on_click=move |_| open.set(false)>{t!(ReviewWatchClose)}</Button>
            <Button variant=ButtonStyle::GlassProminent on_click=save>{t!(ReviewWatchSave)}</Button>
        }
    };
    view! {
        <Dialog open=open title=t!(ReviewWatchTitle) footer=footer>
            <VStack class="ui-gap-12">
                <p class="t-subheadline t-secondary">{t!(ReviewWatchIntro)}</p>
                <Show when=move || offered.with(|o| !o.is_empty())>
                    <span class="t-headline">{t!(ReviewWatchInList)}</span>
                    <RepoList
                        search=mine
                        label=Signal::derive(move || t!(ReviewWatchInList))
                        selected=chosen
                        on_toggle=Callback::new(toggle)
                    >
                        <p class="t-footnote t-secondary">{t!(ReviewWatchInListHint)}</p>
                    </RepoList>
                </Show>
                <span class="t-headline">{t!(ReviewWatchMore)}</span>
                <RepoList
                    search=all
                    label=Signal::derive(move || t!(SetupReposListLabel))
                    selected=chosen
                    on_toggle=Callback::new(toggle)
                >
                    <Message feedback=list_error />
                    {move || {
                        if loading.get() {
                            return Some(view! { <p class="t-footnote t-secondary" role="status">{t!(SetupReposLoading)}</p> }.into_any());
                        }
                        list.with(|l| l.as_ref().map(|l| (l.repos.len(), l.truncated)))
                            .map(|(found, truncated)| {
                                view! {
                                    <p class="t-footnote t-secondary" role="status">
                                        {repo_summary(found, all.matching(), chosen.with(Vec::len), truncated).render(lang())}
                                    </p>
                                }
                                .into_any()
                            })
                    }}
                </RepoList>
                <TextField
                    label=t!(SetupReposManualLabel)
                    value=manual
                    placeholder=t!(SetupReposManualPlaceholder)
                    hint=t!(SetupReposManualHint)
                    autocomplete="off"
                />
                <HStack class="ui-gap-12">
                    <Button on_click=add_manual>{t!(SetupReposAdd)}</Button>
                </HStack>
                <Message feedback=manual_feedback />
                <span class="t-headline">{t!(ReviewWatchChosen)}</span>
                <Show when=move || chosen.with(Vec::is_empty)>
                    <p class="t-footnote t-secondary">{t!(ReviewWatchNoneChosen)}</p>
                </Show>
                <ul class="ui-checklist">
                    <For each=move || chosen.get() key=|r| r.clone() let:name>
                        <li>
                            <span class="ck-repo-name">{name.clone()}</span>
                            " "
                            <Button
                                variant=ButtonStyle::Borderless
                                on_click={
                                    let name = name.clone();
                                    move |_| chosen.update(|c| c.retain(|r| *r != name))
                                }
                            >
                                {t!(SetupReposRemove)}
                            </Button>
                        </li>
                    </For>
                </ul>
                <Message feedback=feedback />
            </VStack>
        </Dialog>
    }
}

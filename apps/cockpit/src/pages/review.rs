//! Pull request review: in the middle the diff, on the right the comments that the agent
//! prepared. Sending only happens once every suggestion has been decided.

use cockpit_core::{
    Action, AgentRun, Checks, Decision, Level, MergeMethod, PrKey, Review, RunKind, Suggestion,
    SuggestionDiff, Verdict,
};
use feature_ui::*;
use leptos::prelude::*;

use crate::{
    access_hint::{AccessHint, problem_of, use_github_access},
    pages::inbox::new_ticket::NewTicketDialog,
    route::Route,
    server,
    store::{Store, use_store},
    view,
};

#[component]
pub fn ReviewPage(number: Option<PrKey>) -> impl IntoView {
    let store = use_store();
    // "No pull requests" is only true if GitHub shows every configured repo.
    let (access, recheck) = use_github_access();
    // On a narrow screen the list is the level without a number in the address.
    let level = if number.is_some() {
        StackLevel::Detail
    } else {
        StackLevel::List
    };
    // A deep link stays open. Keep the implicit selection while it still matches the scope.
    let number = StoredValue::new(number);
    let current = Memo::new(move |previous: Option<&Option<PrKey>>| {
        store.ws.with(|w| {
            if let Some(key) = number.get_value() {
                return w.review(key).map(Review::key);
            }
            w.preferred_review(previous.and_then(Option::as_ref), store.ticket_provider())
        })
    });

    // Which pull requests the list shows: the persisted filter (repos, projects, whose).
    let filter_open = RwSignal::new(false);
    // Repos of the list whose pull requests are only partly loaded, and the dialog to watch them.
    let watch_open = RwSignal::new(false);
    let unwatched = watch::unwatched(store, access);
    // Sections per repo; collapsed ones are remembered per browser.
    let collapsed = RwSignal::new(sections::load());
    sections::reveal(store, collapsed, number.get_value());
    sections::keys(store, collapsed, Signal::derive(move || current.get()));
    let list = move || sections::list(store, collapsed, current.get());
    let filtered_out = move || {
        store.ws.with(|w| {
            !w.reviews.is_empty()
                && w.reviews_filtered(&w.review_filter, None, store.ticket_provider())
                    .is_empty()
        })
    };
    let no_reviews = move || store.ws.with(|w| w.reviews.is_empty());

    view! {
        <SplitView
            layout=SplitLayout::DetailWide
            level=level
            back_label=t!(ReviewBack)
            back_href=Route::Review(None).hash()
        >
            <PickerPane label=t!(ReviewListLabel) title=t!(ReviewTitle)>
                <div class="ui-hstack ui-gap-8 ui-flex-wrap">
                    <Show when=move || store.github_connected() || !no_reviews()>
                        {filter::filter_button(store, filter_open)}
                    </Show>
                    <Show when=move || store.github_connected()>
                        <Button size=ControlSize::Small on_click=move |_| watch_open.set(true)>
                            {t!(ReviewWatchOpen)}
                        </Button>
                    </Show>
                </div>
                {filter::filter_summary(store)}
                {filter::filter_dialog(store, filter_open)}
                {watch::watch_dialog(watch_open, unwatched, recheck)}
                {list}
                <Show when=move || filtered_out()>
                    <p class="ck-empty t-footnote t-secondary">{t!(ReviewFilterNoneTitle)}</p>
                </Show>
                {watch::watch_hint(unwatched)}
                <Show when=move || no_reviews() && problem_of(&access).is_none()>
                    <p class="ck-empty t-footnote t-secondary">{t!(ReviewListEmpty)}</p>
                </Show>
            </PickerPane>
            <For each=move || current.get() key=PrKey::clone let:key>
                <ReviewPanes store=store pr=key />
            </For>
            <Show when=move || current.with(Option::is_none)>
                        <Pane label=t!(ReviewPane)>
                            <PaneBody>
                                {move || if no_reviews() && let Some(a) = problem_of(&access) {
                                    view! { <AccessHint access=a recheck=recheck /> }.into_any()
                                } else if no_reviews() {
                                    view! {
                                        <EmptyState
                                            title=t!(ReviewEmptyTitle)
                                            text=t!(ReviewEmptyText)
                                            icon=icons::GIT_PR
                                        >
                                            <Button size=ControlSize::Small variant=ButtonStyle::GlassProminent href=Route::Setup.hash()>
                                                {t!(ReviewSetup)}
                                            </Button>
                                        </EmptyState>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <EmptyState
                                            title=t!(ReviewMissingTitle)
                                            text=t!(ReviewMissingText)
                                            icon=icons::GIT_PR
                                        >
                                            <Button size=ControlSize::Small href=Route::Inbox(cockpit_core::Filter::All).hash()>
                                                {t!(ReviewToInbox)}
                                            </Button>
                                        </EmptyState>
                                    }
                                        .into_any()
                                }}
                            </PaneBody>
                        </Pane>
            </Show>
        </SplitView>
        <NewTicketDialog store=store button=false />
    }
}

/// Keep UI drafts and panel state for one exact review across snapshot updates.
#[component]
fn ReviewPanes(store: Store, pr: PrKey) -> impl IntoView {
    // State of the line comments in the diff.
    let lines = LineUi {
        open: RwSignal::new(None),
        draft: RwSignal::new(String::new()),
        editing: RwSignal::new(None),
        edit_text: RwSignal::new(String::new()),
        suggest: RwSignal::new(false),
        code: RwSignal::new(String::new()),
        edit_suggest: RwSignal::new(false),
        edit_code: RwSignal::new(String::new()),
    };

    // State of the review panel (tabs, viewed files, commits).
    let panel_ui = PanelUi::new(Some(&pr));

    // State of this pull request, isolated from other review panes.
    let panel = Panel {
        own_comment: RwSignal::new(String::new()),
        editing: RwSignal::new(None),
        edit_text: RwSignal::new(String::new()),
        merge_method: RwSignal::new(MergeMethod::default().id()),
        open_check: RwSignal::new(None),
        review_language: RwSignal::new(None),
    };

    let review = Memo::new(move |_| {
        store.ws.with(|w| {
            w.reviews
                .iter()
                .find(|r| r.number == pr.number && r.repo == pr.repo)
                .cloned()
        })
    });
    move || {
        review.get().map(|r| {
            view! { {diff_pane(store, r.clone(), lines, panel_ui)} {agent_pane(store, r, panel)} }
        })
    }
}

/// `#87 Title`, with several repos `repo#87 Title`.
fn review_label(r: &Review, multi_repo: bool) -> String {
    if multi_repo && !r.repo.is_empty() {
        format!("{}#{} {}", r.repo, r.number, r.title)
    } else {
        format!("#{} {}", r.number, r.title)
    }
}

/// A segmented switch with texts that are looked up at run time (the `ui` one needs `'static`
/// labels).
fn segmented(
    options: Vec<(&'static str, String)>,
    value: impl Fn() -> &'static str + Send + Sync + 'static + Copy,
    on_change: impl Fn(&'static str) + Send + Sync + 'static + Copy,
    aria_label: String,
    stretch: bool,
) -> impl IntoView {
    let class = if stretch {
        "ui-segmented ui-segmented--fill"
    } else {
        "ui-segmented ui-self-start"
    };
    view! {
        <div class=class role="group" aria-label=aria_label>
            {options
                .into_iter()
                .map(|(id, label)| {
                    view! {
                        <button
                            type="button"
                            aria-pressed=move || (value() == id).to_string()
                            on:click=move |_| on_change(id)
                        >
                            {label}
                        </button>
                    }
                })
                .collect_view()}
        </div>
    }
}

/// Inputs of the right column.
#[derive(Clone, Copy)]
struct Panel {
    own_comment: RwSignal<String>,
    /// ID of the suggestion whose text is being edited right now.
    editing: RwSignal<Option<String>>,
    edit_text: RwSignal<String>,
    /// Chosen merge method (ID from `MergeMethod::OPTIONS`).
    merge_method: RwSignal<&'static str>,
    /// Name of the check whose log is expanded.
    open_check: RwSignal<Option<String>>,
    /// The language of the next agent review picked by the user; `None` = detect it.
    review_language: RwSignal<Option<cockpit_i18n::Lang>>,
}

/// Inputs of the line comments in the diff.
#[derive(Clone, Copy)]
struct LineUi {
    /// File and position of the line at which a comment is being written right now.
    open: RwSignal<Option<(String, usize)>>,
    draft: RwSignal<String>,
    /// ID of the own comment that is being edited right now.
    editing: RwSignal<Option<String>>,
    edit_text: RwSignal<String>,
    /// Does the new comment suggest a change? Then the replacement is in `code`.
    suggest: RwSignal<bool>,
    code: RwSignal<String>,
    /// The same for the comment that is being edited right now.
    edit_suggest: RwSignal<bool>,
    edit_code: RwSignal<String>,
}

mod checks;
mod diff;
mod drafts;
mod filter;
mod followups;
mod merge;
mod new_ticket;
mod panel;
mod sections;
mod suggestions;
mod watch;

use checks::{checks_label, checks_section};
use diff::diff_pane;
use drafts::{code_rows, draft_notes, location_label};
use followups::followup_section;
use merge::merge_section;
use panel::{PanelUi, panel_body};
use suggestions::agent_pane;

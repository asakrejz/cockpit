use cockpit_core::Person;
use feature_ui::*;
use leptos::prelude::*;

use super::{Story, common::Section, sample};

pub const STORY: Story = Story {
    id: "app-blocks",
    title: "App-Bausteine",
    group: "Beispiele",
    description: "Bausteine für Arbeits-Apps wie das Cockpit: Status, Avatar, Inbox, Kommentare, Diff, Vorschläge und Fortschritt. Die Einträge stammen aus den Beispieldaten der App (COCKPIT_SEED=demo).",
    api: ".ui-status · .ui-avatar · .ui-chip · .ui-inbox-row · .ui-comment · .ui-diff · .ui-suggestion · .ui-timeline · .ui-steps",
    render,
};

const STEPS: &[&str] = &["Jira", "GitHub", "Agent"];
const VERDICTS: &[(&str, &str)] = &[
    ("comment", "Kommentieren"),
    ("approve", "Genehmigen"),
    ("changes", "Änderungen"),
];

/// The state of a step as the timeline shows it.
fn timeline_state(state: cockpit_core::StepState) -> StepState {
    match state {
        cockpit_core::StepState::Pending => StepState::Pending,
        cockpit_core::StepState::Active => StepState::Active,
        cockpit_core::StepState::Done => StepState::Done,
    }
}

fn render() -> AnyView {
    let selected = RwSignal::new(0usize);
    let step = RwSignal::new(1usize);
    let progress = RwSignal::new(2usize);
    let state = RwSignal::new(SuggestionState::Pending);
    let verdict = RwSignal::new("comment");
    let note = RwSignal::new(String::new());
    // Diff with selectable lines: position of the chosen line.
    let line = RwSignal::new(None::<usize>);

    // Sample data: the ticket BAU-142 with the comment of Lena, the pull request #87 (the
    // branch, its review), the ticket BAU-150 and the finished agent run of BAU-138.
    let ticket = sample::item("BAU-142");
    let comment = ticket
        .comments
        .first()
        .cloned()
        .expect("sample comment on BAU-142");
    let branch = sample::item("acme/app#87").branch.unwrap_or_default();
    let inbox = [ticket, sample::item("acme/app#87"), sample::item("BAU-150")];
    let review = sample::review(87);
    let suggestion = review
        .suggestions
        .first()
        .cloned()
        .expect("sample suggestion on #87");
    let run = sample::run();
    let total = sample::run_steps(&run, 0).len();

    // The texts and rows of the view are prepared here: the view macro moves what it uses.
    let lena = comment.author.clone();
    let lena_name = lena.name_in(lang());
    let lena_initials = lena.initials_in(lang());
    let lena_avatar = lena_initials.clone();
    let lena_text = comment.text_in(lang());
    let lena_rich = comment.rich.clone().unwrap_or_default();
    let lena_time = comment.time.clone();
    let me = Person::me();
    let me_name = me.name_in(lang());
    let me_initials = me.initials_in(lang());
    let me_avatar = me_initials.clone();
    let base = review.base.clone();
    let tokens = sample::diff_rows(sample::file(&review, "tokens.css"));
    let components = sample::diff_rows(sample::file(&review, "components.css"));
    let suggestion_location = suggestion.location.clone();
    let suggestion_level = suggestion.level.label_msg().render(lang());
    let suggestion_text = suggestion.text.clone();

    view! {
        <Section title="Status · Avatar · Chip" api="<Status tone> · <Avatar initials agent large> · <Chip>">
            <Card>
                <CardBody css="gap: 16px">
                    <HStack spacing="16px">
                        {StatusTone::ALL
                            .map(|tone| view! { <Status tone=tone>{tone.id()}</Status> })
                            .into_iter()
                            .collect_view()}
                    </HStack>
                    <HStack spacing="12px">
                        <Avatar initials=me_avatar />
                        <Avatar initials=lena_avatar large=true />
                        <Avatar agent=true />
                        <Avatar agent=true large=true />
                        <Chip>
                            <Icon path=icons::GIT_BRANCH size=13 stroke=2.2 />
                            {branch}
                        </Chip>
                        <Chip>{base}</Chip>
                    </HStack>
                </CardBody>
            </Card>
        </Section>

        <Section title="Inbox & Kommentare" api="<InboxRow selected on_select> · <UnreadDot> · <CommentBubble own> · <Textarea>">
            <Grid cols=2 spacing="20px">
                <Pane label="Inbox">
                    <ul style="list-style: none; margin: 0; padding: 8px 0">
                        {inbox
                            .into_iter()
                            .enumerate()
                            .map(|(i, item)| {
                                let key = item.display_key();
                                let source = item.source.label();
                                let reason = item.reason_line().render(lang());
                                let owner = item.owner.clone();
                                view! {
                                    <InboxRow
                                        selected=Signal::derive(move || selected.get() == i)
                                        on_select=move |_| selected.set(i)
                                    >
                                        <UnreadDot read=Signal::derive(move || selected.get() == i) />
                                        <span class="ui-vstack" style="--spacing: 4px; flex: 1 1 auto; min-width: 0">
                                            <span class="ui-hstack" style="--spacing: 6px">
                                                <Badge variant=BadgeVariant::Neutral>{source}</Badge>
                                                <span class="t-footnote t-mono t-secondary">{key}</span>
                                                <span class="ui-spacer"></span>
                                                <span class="t-footnote t-secondary">{item.time.clone()}</span>
                                            </span>
                                            <span class="t-headline">{item.title.clone()}</span>
                                            <span class="ui-hstack" style="--spacing: 8px">
                                                <span class="t-subheadline t-secondary ui-grow">{reason}</span>
                                                <Avatar
                                                    initials=owner.initials_in(lang())
                                                    title=owner.name_in(lang())
                                                />
                                            </span>
                                        </span>
                                    </InboxRow>
                                }
                            })
                            .collect_view()}
                    </ul>
                </Pane>
                <VStack spacing="12px">
                    <CommentBubble
                        who=lena_name
                        initials=lena_initials
                        time=lena_time
                        text=lena_text
                        rich=lena_rich
                    />
                    <CommentBubble
                        who=me_name
                        initials=me_initials
                        time="gerade eben"
                        text="Schaue ich mir an."
                        own=true
                    />
                    <Textarea value=note label="Antwort" placeholder="Antworten …" min_height="72px" />
                </VStack>
            </Grid>
        </Section>

        <Section title="Diff mit auswählbaren Zeilen" api="<Diff on_select selected below>">
            <Diff
                label="tokens.css"
                rows=tokens
                on_select=Some(
                    Callback::new(move |i: usize| line.update(|l| *l = if *l == Some(i) { None } else { Some(i) })),
                )
                selected=line
                below=Some(
                    Callback::new(move |i: usize| {
                        view! {
                            {move || {
                                (line.get() == Some(i))
                                    .then(|| {
                                        view! {
                                            <div class="ui-diff__note">
                                                <span class="t-footnote t-secondary">"Inhalt unter Zeile "{i + 1}</span>
                                                <p class="t-subheadline">
                                                    "Der Slot nimmt beliebige Bausteine auf, hier ein Hinweis."
                                                </p>
                                            </div>
                                        }
                                    })
                            }}
                        }
                            .into_any()
                    }),
                )
            />
        </Section>

        <Section title="Diff & Vorschlag" api="<Diff rows> · <SuggestionCard state> · <SegmentedPicker stretch>">
            <Grid cols=2 spacing="20px">
                <Diff
                    label="components.css"
                    rows=components
                />
                <VStack spacing="12px">
                    <SuggestionCard state=state>
                        <div class="ui-hstack" style="--spacing: 8px">
                            <span class="t-footnote t-mono t-secondary">{suggestion_location}</span>
                            <span class="ui-spacer"></span>
                            <Badge variant=BadgeVariant::Neutral>{suggestion_level}</Badge>
                        </div>
                        <p class="t-subheadline">{suggestion_text}</p>
                        <HStack spacing="8px">
                            <Button
                                variant=ButtonStyle::BorderedProminent
                                size=ControlSize::Small
                                on_click=move |_| state.set(SuggestionState::Approved)
                            >
                                "Freigeben"
                            </Button>
                            <Button
                                size=ControlSize::Small
                                destructive=true
                                on_click=move |_| state.set(SuggestionState::Declined)
                            >
                                "Ablehnen"
                            </Button>
                            <Button
                                variant=ButtonStyle::Borderless
                                size=ControlSize::Small
                                on_click=move |_| state.set(SuggestionState::Pending)
                            >
                                "Zurücksetzen"
                            </Button>
                        </HStack>
                    </SuggestionCard>
                    <SegmentedPicker
                        options=VERDICTS
                        value=verdict
                        on_change=move |id| verdict.set(id)
                        aria_label="Ergebnis"
                        stretch=true
                    />
                </VStack>
            </Grid>
        </Section>

        <Section title="Fortschritt" api="<Steps labels current> · <Progress value max> · <Timeline> · <Log>">
            <Grid cols=2 spacing="20px">
                <VStack spacing="16px">
                    <Steps labels=STEPS current=step />
                    <Progress value=progress max=total label="Fortschritt" />
                    <HStack>
                        <Button on_click=move |_| progress.update(|p| *p = (*p + 1) % (total + 1))>"Timeline weiter"</Button>
                        <Button on_click=move |_| step.update(|s| *s = (*s + 1) % 4)>"Schritte weiter"</Button>
                    </HStack>
                    <Log text=Signal::derive(move || {
                        format!("› Schritt {} von {total}\n› Onboarding bei {}", progress.get().min(total), step.get())
                    }) />
                </VStack>
                <Timeline>
                    {move || {
                        sample::run_steps(&run, progress.get())
                            .into_iter()
                            .enumerate()
                            .map(|(i, s)| {
                                view! {
                                    <TimelineStep
                                        number=i + 1
                                        state=timeline_state(s.state)
                                        title=s.title.render(lang())
                                        text=s.text.render(lang())
                                    />
                                }
                            })
                            .collect_view()
                    }}
                </Timeline>
            </Grid>
        </Section>
    }
    .into_any()
}

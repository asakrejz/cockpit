//! The fields a project requires for a new ticket beyond the ones the dialog always has: they
//! load (read only) for the chosen project and issue type, and their values go with
//! `Action::CreateJiraTicket`.

use std::collections::BTreeMap;

use cockpit_core::api::{IssueType, RequiredField, RequiredFieldKind};
use cockpit_core::{RequiredFieldInput, RequiredFieldValue};
use leptos::task::spawn_local;

use super::*;

/// Project key and issue type ID.
type Key = (String, String);

/// What the server said for one [`Key`]: the fields, or why they could not be read.
type Answer = (Key, Result<Vec<RequiredField>, String>);

/// The state of the required fields of the dialog.
#[derive(Clone, Copy)]
pub(super) struct Required {
    project: RwSignal<String>,
    issue_type: RwSignal<String>,
    /// The issue types of one project, which turn the chosen name into its ID.
    types: RwSignal<(String, Vec<IssueType>)>,
    answer: RwSignal<Option<Answer>>,
    /// What the user typed or chose, by field ID.
    values: RwSignal<BTreeMap<String, String>>,
}

fn input(kind: &RequiredFieldKind, value: String) -> Option<RequiredFieldInput> {
    match kind {
        RequiredFieldKind::Text => Some(RequiredFieldInput::Text(value)),
        RequiredFieldKind::Paragraph => Some(RequiredFieldInput::Paragraph(value)),
        RequiredFieldKind::Number => Some(RequiredFieldInput::Number(value)),
        RequiredFieldKind::Choice(_) => Some(RequiredFieldInput::Option(value)),
        RequiredFieldKind::Unsupported(_) => None,
    }
}

impl Required {
    pub(super) fn new(
        open: RwSignal<bool>,
        project: RwSignal<String>,
        issue_type: RwSignal<String>,
    ) -> Self {
        let this = Self {
            project,
            issue_type,
            types: RwSignal::new(Default::default()),
            answer: RwSignal::new(None),
            values: RwSignal::new(BTreeMap::new()),
        };
        // The fields follow project and issue type. A failed read is tried again when the
        // dialog opens the next time.
        Effect::new(move |_| {
            let (shown, key) = (open.get(), this.key());
            let Some(key) = key.filter(|_| shown) else {
                return;
            };
            let loaded = this
                .answer
                .with_untracked(|a| matches!(a, Some((k, Ok(_))) if *k == key));
            if loaded {
                return;
            }
            this.answer.set(None);
            this.values.set(BTreeMap::new());
            spawn_local(async move {
                let result = server::fetch_jira_create_fields(&key.0, &key.1)
                    .await
                    .map(|r| r.fields)
                    .map_err(|e| e.message());
                if this.key_untracked().as_ref() == Some(&key) {
                    this.answer.set(Some((key, result)));
                }
            });
        });
        this
    }

    /// Remembers the issue types the dialog offers for `project`.
    pub(super) fn offer(&self, project: &str, types: &[IssueType]) {
        self.types.set((project.to_string(), types.to_vec()));
    }

    /// Forgets what was filled in, after a ticket was sent off. The fields are read again when
    /// the dialog opens the next time, so the inputs start empty.
    pub(super) fn clear(&self) {
        self.answer.set(None);
        self.values.set(BTreeMap::new());
    }

    fn key(&self) -> Option<Key> {
        let (project, name) = (self.project.get(), self.issue_type.get());
        self.types.with(|t| key_of(t, project, &name))
    }

    fn key_untracked(&self) -> Option<Key> {
        let (project, name) = (
            self.project.get_untracked(),
            self.issue_type.get_untracked(),
        );
        self.types.with_untracked(|t| key_of(t, project, &name))
    }

    /// May the ticket be created? Not while the issue types or fields of the choice are still
    /// loading, with a field Cockpit cannot fill in, or with one left empty. If the fields
    /// cannot be read, Jira is left to name what is missing.
    pub(super) fn ready(&self) -> bool {
        if self.types.with(|t| t.0 != self.project.get()) {
            return false;
        }
        let Some(key) = self.key() else {
            return true;
        };
        self.answer.with(|a| match a {
            Some((k, Ok(fields))) if *k == key => self.values.with(|values| {
                fields.iter().all(|f| {
                    let value = values.get(&f.id).cloned().unwrap_or_default();
                    input(&f.kind, value).is_some_and(|i| i.is_filled())
                })
            }),
            Some((k, Err(_))) => *k == key,
            _ => false,
        })
    }

    /// The filled in fields of the shown choice.
    pub(super) fn fields(&self) -> Vec<RequiredFieldValue> {
        let key = self.key_untracked();
        self.answer.with_untracked(|a| match a {
            Some((k, Ok(fields))) if Some(k) == key.as_ref() => fields
                .iter()
                .filter_map(|f| {
                    let value = self.values.with_untracked(|v| v.get(&f.id).cloned());
                    Some(RequiredFieldValue {
                        id: f.id.clone(),
                        value: input(&f.kind, value.unwrap_or_default())?,
                    })
                })
                .collect(),
            _ => Vec::new(),
        })
    }
}

fn key_of(types: &(String, Vec<IssueType>), project: String, name: &str) -> Option<Key> {
    if types.0 != project {
        return None;
    }
    let found = types.1.iter().find(|t| t.name == name)?;
    Some((project, found.id.clone()))
}

/// A text of one required field; what is typed goes into `values`.
fn typed(required: Required, id: String) -> RwSignal<String> {
    let value = RwSignal::new(
        required
            .values
            .with_untracked(|v| v.get(&id).cloned())
            .unwrap_or_default(),
    );
    Effect::new(move |_| {
        let now = value.get();
        required.values.update(|v| {
            v.insert(id.clone(), now);
        });
    });
    value
}

fn field_view(required: Required, field: RequiredField) -> AnyView {
    let RequiredField { id, name, kind } = field;
    match kind {
        RequiredFieldKind::Text => {
            view! { <TextField label=name value=typed(required, id) /> }.into_any()
        }
        RequiredFieldKind::Paragraph => view! {
            <div class="ui-vstack ui-gap-4">
                <span class="ui-field__label" aria-hidden="true">{name.clone()}</span>
                <Textarea label=name value=typed(required, id) />
            </div>
        }
        .into_any(),
        RequiredFieldKind::Number => {
            let value = typed(required, id);
            let wrong = Signal::derive(move || {
                value.with(|v| {
                    !v.trim().is_empty() && !RequiredFieldInput::Number(v.clone()).is_filled()
                })
            });
            view! {
                <TextField label=name value=value hint=t!(InboxNewTicketFieldsNumberHint) error=wrong />
            }
            .into_any()
        }
        RequiredFieldKind::Choice(options) => {
            let mut list = vec![(String::new(), t!(InboxNewTicketFieldsChoose))];
            list.extend(options.into_iter().map(|o| (o.id, o.name)));
            let chosen = id.clone();
            view! {
                <Select
                    options=Signal::stored(list)
                    value=Signal::derive(move || {
                        required.values.with(|v| v.get(&chosen).cloned()).unwrap_or_default()
                    })
                    label=name
                    on_change=move |option: String| {
                        required.values.update(|v| {
                            v.insert(id.clone(), option);
                        });
                    }
                />
            }
            .into_any()
        }
        // Named together above the fields.
        RequiredFieldKind::Unsupported(_) => ().into_any(),
    }
}

/// The required fields of the chosen project and issue type, or why the ticket has to be
/// created in Jira.
#[component]
pub(super) fn RequiredFields(required: Required) -> impl IntoView {
    // Only a new answer rebuilds the inputs, so typing keeps the focus.
    let shown = Memo::new(move |_| {
        let key = required.key()?;
        Some(
            required
                .answer
                .with(|a| a.clone().filter(|(k, _)| *k == key)),
        )
    });
    move || match shown.get() {
        None => ().into_any(),
        Some(None) => view! {
            <p class="t-footnote t-secondary">{t!(InboxNewTicketFieldsLoading)}</p>
        }
        .into_any(),
        Some(Some((_, Err(message)))) => view! {
            <p class="t-footnote t-secondary">
                {t!(InboxNewTicketFieldsFailed, message = message)}
            </p>
        }
        .into_any(),
        Some(Some((_, Ok(fields)))) => {
            let unsupported: Vec<String> = fields
                .iter()
                .filter(|f| matches!(f.kind, RequiredFieldKind::Unsupported(_)))
                .map(|f| f.name.clone())
                .collect();
            if unsupported.is_empty() {
                fields
                    .into_iter()
                    .map(|f| field_view(required, f))
                    .collect_view()
                    .into_any()
            } else {
                view! {
                    <p class="t-footnote" role="alert">
                        {t!(InboxNewTicketFieldsUnsupported, fields = unsupported.join(", "))}
                    </p>
                }
                .into_any()
            }
        }
    }
}

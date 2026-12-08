//! The shape of a ticket draft, with the cases the runner tests too (`draft.test.ts`).

use cockpit_core::Priority;
use cockpit_core::draft::{MAX_DESCRIPTION, MAX_TITLE, clean_draft};
use serde::Deserialize;

#[derive(Deserialize)]
struct Fields {
    title: String,
    description: String,
    issue_type: String,
    priority: String,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    input: Fields,
    issue_types: Vec<String>,
    expected: Option<Fields>,
}

fn word(p: Option<Priority>) -> &'static str {
    match p {
        Some(Priority::Highest) => "highest",
        Some(Priority::High) => "high",
        Some(Priority::Medium) => "medium",
        Some(Priority::Low) => "low",
        Some(Priority::Lowest) => "lowest",
        None => "",
    }
}

#[test]
fn shared_cases() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/draft_cases.json")).expect("valid cases");
    assert!(cases.len() >= 5);
    for case in cases {
        let i = &case.input;
        let got = clean_draft(
            &i.title,
            &i.description,
            &i.issue_type,
            &i.priority,
            &case.issue_types,
        );
        match (got, case.expected) {
            (None, None) => {}
            (Some(g), Some(e)) => {
                assert_eq!(g.title, e.title, "{}", case.name);
                assert_eq!(g.description, e.description, "{}", case.name);
                assert_eq!(g.issue_type, e.issue_type, "{}", case.name);
                assert_eq!(word(g.priority), e.priority, "{}", case.name);
            }
            (got, _) => panic!("{}: {got:?}", case.name),
        }
    }
}

#[test]
fn long_texts_are_cut_at_the_shared_limits() {
    let d = clean_draft(&"ä".repeat(400), &"😀".repeat(9_000), "", "", &[]).expect("a title");
    assert_eq!(d.title.chars().count(), MAX_TITLE);
    assert_eq!(d.description.chars().count(), MAX_DESCRIPTION);
    assert!(d.title.ends_with('…') && d.description.ends_with('…'));
}

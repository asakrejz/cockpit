use super::*;

#[test]
fn explicit_targets_do_not_fall_back_to_another_transition() {
    let rules: StatusOverrides =
        serde_json::from_str(r#"{"Fachliche Abnahme":"Review","Parked":"Open"}"#).unwrap();
    assert_eq!(rules.of(" Fachliche Abnahme "), Some(TicketStatus::Review));
    assert!(rules.accepts(
        "Fachliche Abnahme",
        TicketStatus::Review,
        TicketStatus::Open
    ));
    assert!(!rules.accepts("In Review", TicketStatus::Review, TicketStatus::Review));
    assert!(!rules.accepts("Parked", TicketStatus::InProgress, TicketStatus::InProgress));
    assert!(rules.accepts(
        "Working",
        TicketStatus::InProgress,
        TicketStatus::InProgress
    ));
}

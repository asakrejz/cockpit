use super::*;

#[test]
fn request_has_the_documented_form() {
    let json = serde_json::to_string(&ActionRequest {
        action: Action::WakeSnoozed,
    })
    .unwrap();
    assert_eq!(json, r#"{"action":"WakeSnoozed"}"#);
    let back: ActionRequest =
        serde_json::from_str(r#"{"action":{"MarkDone":{"item":"bau142"}}}"#).unwrap();
    assert_eq!(
        back.action,
        Action::MarkDone {
            item: "bau142".into()
        }
    );
}

#[test]
fn action_response_without_a_warning_keeps_its_wire_shape() {
    let json = r#"{"revision":3,"logged":1}"#;
    let answer: ActionResponse = serde_json::from_str(json).unwrap();
    assert!(answer.warning.is_none());
    assert_eq!(serde_json::to_string(&answer).unwrap(), json);
}

#[test]
fn event_without_entries_is_readable() {
    let e: ServerEvent = serde_json::from_str(r#"{"revision":3}"#).unwrap();
    assert_eq!(e.revision, 3);
    assert!(e.entries.is_empty());
}

#[test]
fn setup_statuses_read_old_and_partial_json() {
    assert_eq!(
        serde_json::from_str::<EndpointStatus>("{}").unwrap(),
        EndpointStatus::default()
    );
    assert_eq!(
        serde_json::from_str::<ContainerStatus>("{}").unwrap(),
        ContainerStatus::default()
    );
    assert_eq!(
        serde_json::from_str::<Setup>("{}").unwrap(),
        Setup::default()
    );
    let p: EndpointCheck = serde_json::from_str(r#"{"configured":true,"reachable":true}"#).unwrap();
    assert!(p.reachable && !p.key_ok && !p.model_present);
}

#[test]
fn key_input_never_shows_its_value() {
    let e = KeyInput {
        value: "test-wert-123".into(),
    };
    assert!(!format!("{e:?}").contains("test-wert-123"));
}

#[test]
fn config_change_only_sends_touched_sections() {
    let a = ConfigChange {
        github: Some(GitHubInput {
            repos: vec!["firma/app".into()],
        }),
        ..Default::default()
    };
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        r#"{"github":{"repos":["firma/app"]}}"#
    );
    let back: ConfigChange = serde_json::from_str("{}").unwrap();
    assert_eq!(back, ConfigChange::default());
}

#[test]
fn providers_have_stable_names_and_know_their_endpoint_family() {
    for a in Provider::ALL {
        assert_eq!(Provider::from_id(a.id()), Some(a));
        let j = serde_json::to_string(&a).unwrap();
        assert_eq!(j, format!("\"{}\"", a.id()));
    }
    assert_eq!(Provider::default(), Provider::ClaudeAgentSdk);
    assert_eq!(Provider::from_id(" Codex "), Some(Provider::Codex));
    assert_eq!(Provider::from_id("gpt"), None);
    assert!(!Provider::ClaudeAgentSdk.openai_compatible());
    assert!(!Provider::ClaudeCode.openai_compatible());
    assert!(Provider::Codex.openai_compatible());
    assert_eq!(Provider::Codex.vendor(), "OpenAI");
    assert_eq!(Provider::ClaudeCode.vendor(), "Anthropic");
}

#[test]
fn has_key_looks_only_at_the_name_asked_for() {
    let with = |n: &str| Setup {
        keys: vec![KeyResponse {
            name: n.into(),
            set: true,
        }],
        ..Default::default()
    };
    assert!(with("agent-key").has_key("agent-key"));
    assert!(!with("agent-key").has_key("jira"));
    assert!(!Setup::default().has_key("agent-key"));
}

#[test]
fn an_error_body_carries_one_message() {
    let body = ErrorBody::new(cockpit_i18n::msg!(CommonRaw, text = "boom"));
    let json = serde_json::to_string(&body).unwrap();
    assert_eq!(
        json,
        r#"{"error":{"code":"common.raw","args":[["text","boom"]]}}"#
    );
    let back: ErrorBody = serde_json::from_str(&json).unwrap();
    assert_eq!(back.in_lang(cockpit_i18n::Lang::De), "boom");
    // The plain-text form of an error is no error body.
    assert!(serde_json::from_str::<ErrorBody>(r#"{"error":"boom"}"#).is_err());
}

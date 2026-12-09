use super::*;
use crate::api::{Gateway, KeyResponse};
use cockpit_i18n::Lang;
use cockpit_i18n::Msg;

#[test]
fn steps_walk_forward_and_back() {
    assert_eq!(Step::Container.previous(), None);
    assert_eq!(Step::Container.next(), Some(Step::Source));
    assert_eq!(Step::Source.next(), Some(Step::Jira));
    assert_eq!(Step::Done.next(), None);
    assert_eq!(Step::Done.previous(), Some(Step::Live));
    assert_eq!(Step::Live.previous(), Some(Step::Model));
    for s in Step::ALL {
        assert_eq!(Step::from_id(s.id()), Some(s));
    }
    assert_eq!(Step::from_id("unsinn"), None);
}

#[test]
fn steps_are_numbered_among_the_shown_ones() {
    use crate::TicketProvider;
    assert_eq!(Step::count(TicketProvider::Jira), Step::ALL.len() - 2);
    assert_eq!(
        Step::count(TicketProvider::OpenProject),
        Step::ALL.len() - 2
    );
    assert_eq!(Step::Projects.number(TicketProvider::Jira), None);
    assert_eq!(Step::OpenProject.number(TicketProvider::Jira), None);
    assert_eq!(
        Step::OpenProject.number(TicketProvider::OpenProject),
        Some(3)
    );
    assert_eq!(Step::Jira.number(TicketProvider::OpenProject), None);
    assert_eq!(Step::Model.number(TicketProvider::Jira), Some(5));
    assert_eq!(Step::Jira.number(TicketProvider::GitHubProjects), None);
    assert_eq!(Step::GitHub.number(TicketProvider::GitHubProjects), Some(3));
    for from in TicketProvider::ALL {
        let last = Step::shown_steps(from).last();
        assert_eq!(last, Some(Step::Done));
        assert_eq!(Step::Done.number(from), Some(Step::count(from)));
    }
}

#[test]
fn step_addresses_use_english_ids() {
    assert_eq!(Step::Model.hash(), "#/setup/model");
    assert_eq!(Step::Done.hash(), "#/setup/done");
    assert_eq!(Step::from_id("modell"), None);
    assert_eq!(Step::from_id("fertig"), None);
    assert_eq!(Step::from_id("JIRA"), Some(Step::Jira));
}

fn line(step: Step, tone: Tone) -> Line {
    Line {
        name: Msg::raw("x"),
        tone,
        text: Msg::raw(""),
        step,
    }
}

#[test]
fn assistant_opens_at_first_open_step_or_the_last() {
    let lines = [
        line(Step::Container, Tone::Good),
        line(Step::Jira, Tone::Open),
        line(Step::GitHub, Tone::Problem),
    ];
    assert_eq!(first_open_step(&lines), Step::Jira);
    assert_eq!(first_open_step(&lines[..1]), Step::Done);
    assert_eq!(first_open_step(&[]), Step::Done);
}

#[test]
fn a_message_can_name_its_step() {
    assert_eq!(
        step_mentioned("Das Client-Secret fehlt – trage es im Schritt „GitHub“ ein."),
        Some(Step::GitHub)
    );
    assert_eq!(
        step_mentioned("Im Schritt „Modell“ im Feld „Key“."),
        Some(Step::Model)
    );
    assert_eq!(
        step_mentioned("Open the step “Container” first."),
        Some(Step::Container)
    );
    assert_eq!(step_mentioned("Im Schritt „Unbekannt“."), None);
    assert_eq!(step_mentioned("Kein Hinweis"), None);
    assert_eq!(step_mentioned("Schritt „offen"), None);
}

#[test]
fn first_start_is_detected() {
    let e = Setup::default();
    let from = ServiceStatus::default();
    let l = EndpointStatus::default();
    assert!(nothing_set_up(&e, &from, &from, &l));
    let with_id = Setup {
        github_client_id: Some("Iv1".into()),
        ..Default::default()
    };
    assert!(!nothing_set_up(&with_id, &from, &from, &l));
    let an = ServiceStatus {
        connected: true,
        ..Default::default()
    };
    assert!(!nothing_set_up(&e, &an, &from, &l));
    let llm = EndpointStatus {
        key: true,
        ..Default::default()
    };
    assert!(!nothing_set_up(&e, &from, &from, &llm));
}

#[test]
fn keys_are_trimmed_and_checked_without_echo() {
    assert_eq!(key_verify("  test-wert-123\n").unwrap(), "test-wert-123");
    for bad in ["", "   ", "a\nb", "a\u{0}b"] {
        let error = key_verify(bad).unwrap_err();
        assert!(!error.render(Lang::De).contains('\u{0}'));
    }
    let long = "x".repeat(MAX_KEYS + 1);
    assert!(key_verify(&long).is_err());
    let msg = key_verify("geheim\nzwei").unwrap_err();
    assert!(
        !msg.render(Lang::De).contains("geheim"),
        "{}",
        msg.render(Lang::De)
    );
}

#[test]
fn only_known_key_names() {
    for n in [
        "github-oauth",
        "atlassian-oauth",
        "agent-key",
        "jira",
        "github",
    ] {
        assert!(key_name_allowed(n));
    }
    for n in [
        "",
        "github-oauth-token",
        "../x",
        "Jira",
        "atlassian",
        "litellm",
    ] {
        assert!(!key_name_allowed(n), "{n}");
    }
}

#[test]
fn jira_site_in_all_spellings() {
    for input in [
        "firma",
        "Firma.atlassian.net",
        "https://firma.atlassian.net/",
        "https://firma.atlassian.net/jira/software/projects/BAU/boards/1",
        "  firma.atlassian.net  ",
    ] {
        assert_eq!(
            jira_site_read(input).unwrap(),
            "https://firma.atlassian.net",
            "{input}"
        );
    }
    assert_eq!(jira_site_read("").unwrap(), "");
    // Only the own machine works without https.
    assert_eq!(
        jira_site_read("http://127.0.0.1:9911/x").unwrap(),
        "http://127.0.0.1:9911"
    );
    assert!(jira_site_read("http://127.0.0.1:").is_err());
    assert!(jira_site_read("http://127.0.0.1.evil.example").is_err());
    assert_eq!(
        jira_site_read("jira.firma.example").unwrap(),
        "https://jira.firma.example"
    );
    for bad in [
        "http://firma.atlassian.net",
        "ftp://x",
        "fir ma",
        "https://",
        "fi_rma",
    ] {
        assert!(jira_site_read(bad).is_err(), "{bad}");
    }
}

#[test]
fn projects_are_uppercased_and_deduplicated() {
    assert_eq!(
        projects_read("bau, web;BAU\nops"),
        vec!["BAU", "WEB", "OPS"]
    );
    assert!(projects_read("  ").is_empty());
}

#[test]
fn repos_from_names_and_urls() {
    assert_eq!(
        repos_read(
            "firma/app, https://github.com/firma/web.git\ngithub.com/firma/api/pull/3 firma/app"
        )
        .unwrap(),
        vec!["firma/app", "firma/web", "firma/api"]
    );
    assert!(repos_read("").unwrap().is_empty());
    for bad in ["app", "firma/", "/app", "fi rma/app x", "firma/ap$p"] {
        assert!(repos_read(bad).is_err(), "{bad}");
    }
}

#[test]
fn endpoint_url_gets_a_scheme() {
    assert_eq!(
        endpoint_url_read("localhost:4000/").unwrap(),
        "http://localhost:4000"
    );
    assert_eq!(
        endpoint_url_read(" https://llm.firma.example ").unwrap(),
        "https://llm.firma.example"
    );
    assert_eq!(endpoint_url_read("").unwrap(), "");
    for bad in ["ftp://x", "http://", "a b", "https:///"] {
        assert!(endpoint_url_read(bad).is_err(), "{bad}");
    }
}

#[test]
fn client_ids_have_no_spaces() {
    assert_eq!(client_id_read(" Iv23li ").unwrap(), "Iv23li");
    assert!(client_id_read("Iv23 li").is_err());
    assert_eq!(client_id_read("").unwrap(), "");
}

fn oauth(connected: bool) -> ServiceStatus {
    ServiceStatus {
        connected,
        kind: if connected {
            AuthKind::OAuth
        } else {
            AuthKind::None
        },
        ..Default::default()
    }
}

#[test]
fn summary_explains_in_plain_words() {
    let empty = summary(&Snapshot::default());
    assert_eq!(empty.len(), 5);
    // The choice of the ticket source has a default and is never open; everything else is.
    assert_eq!(empty[1].step, Step::Source);
    assert_eq!(empty[1].tone, Tone::Good);
    assert!(
        empty
            .iter()
            .filter(|z| z.step != Step::Source)
            .all(|z| z.tone == Tone::Open),
        "{empty:?}"
    );

    // Client ID there, secret missing: a problem that names the step.
    let mut s = Snapshot::default();
    s.setup.github_client_id = Some("Iv1".into());
    let z = summary(&s);
    assert_eq!(z[3].tone, Tone::Problem);
    assert_eq!(z[3].step, Step::GitHub);
    assert!(z[3].text.render(Lang::De).contains("Client-Secret"));

    // Both there, only signing in missing: open with instructions.
    s.setup.keys = vec![KeyResponse {
        name: "github-oauth".into(),
        set: true,
    }];
    let z = summary(&s);
    assert_eq!(z[3].tone, Tone::Open);
    assert!(z[3].text.render(Lang::De).contains("Mit GitHub anmelden"));

    // Signed in is enough: without any repo the pull requests are found by search.
    s.github = oauth(true);
    assert_eq!(summary(&s)[3].tone, Tone::Good);
    s.setup.github_repos = vec!["firma/app".into()];
    assert_eq!(summary(&s)[3].tone, Tone::Good);
}

#[test]
fn container_and_model_lines() {
    let mut s = Snapshot::default();
    s.container.runtime = Some("docker".into());
    let z = summary(&s);
    assert_eq!(z[0].tone, Tone::Problem);
    s.container.engine_running = true;
    // The engine runs, but the image of the agent is still missing.
    assert_eq!(summary(&s)[0].tone, Tone::Open);
    s.agent.image = true;
    assert_eq!(summary(&s)[0].tone, Tone::Good);

    s.endpoint.configured = true;
    assert_eq!(summary(&s)[4].tone, Tone::Problem);
    s.endpoint.key = true;
    assert!(summary(&s)[4].text.render(Lang::De).contains("Modellname"));
    s.endpoint.model = Some("m".into());
    assert_eq!(summary(&s)[4].tone, Tone::Open);
    s.check = Some(EndpointCheck {
        configured: true,
        reachable: true,
        key_ok: true,
        model_present: true,
        hint: None,
    });
    assert_eq!(summary(&s)[4].tone, Tone::Good);
}

#[test]
fn test_result_tells_where_it_failed() {
    let mut p = EndpointCheck {
        configured: true,
        ..Default::default()
    };
    assert!(
        check_plain_text(&p)
            .1
            .render(Lang::De)
            .contains("antwortet nicht")
    );
    p.reachable = true;
    assert!(check_plain_text(&p).1.render(Lang::De).contains("Key"));
    p.key_ok = true;
    assert!(
        check_plain_text(&p)
            .1
            .render(Lang::De)
            .contains("Modellnamen")
    );
    p.model_present = true;
    assert_eq!(check_plain_text(&p).0, Tone::Good);
    assert_eq!(check_plain_text(&EndpointCheck::default()).0, Tone::Open);
}

#[test]
fn summary_asks_for_the_image_when_the_agent_needs_it() {
    let mut s = Snapshot::default();
    s.container.runtime = Some("docker".into());
    s.container.engine_running = true;
    let z = &summary(&s)[0];
    assert_eq!(z.tone, Tone::Open);
    assert!(z.text.render(Lang::De).contains("Image bauen"));
    s.agent.image = true;
    assert_eq!(summary(&s)[0].tone, Tone::Good);
}

#[test]
fn endpoint_kinds_roundtrip_and_follow_the_url() {
    for a in EndpointKind::ALL {
        assert_eq!(EndpointKind::from_id(a.id()), Some(a));
    }
    let stored = |url, gateway| EndpointKind::from_stored(url, gateway);
    assert_eq!(stored("", Gateway::Standard), EndpointKind::Direct);
    assert_eq!(stored("", Gateway::Kong), EndpointKind::Direct);
    assert_eq!(stored("http://x:1", Gateway::Standard), EndpointKind::Proxy);
    assert_eq!(stored("http://x:1", Gateway::Kong), EndpointKind::Kong);
    assert_eq!(EndpointKind::Kong.gateway(), Gateway::Kong);
    assert_eq!(EndpointKind::Proxy.gateway(), Gateway::Standard);
    assert!(!EndpointKind::Direct.needs_address());
    assert!(EndpointKind::Compatible.needs_address());
    assert!(EndpointKind::Kong.needs_address());
    assert!(
        !EndpointKind::Direct
            .explanation(Provider::ClaudeCode)
            .render(Lang::De)
            .contains("LiteLLM")
    );
    assert!(
        EndpointKind::Direct
            .explanation(Provider::Codex)
            .render(Lang::De)
            .contains("OpenAI")
    );
    assert_eq!(
        EndpointKind::Direct
            .key_label(Provider::Codex)
            .render(Lang::De),
        "OpenAI-API-Key"
    );
}

#[test]
fn model_choice_keeps_an_unknown_saved_model_visible() {
    let list = vec!["claude-a".to_string(), "gpt-x".to_string()];
    let o = model_selection(&list, "claude-a");
    assert_eq!(o.len(), 2);
    assert!(o.iter().all(|m| !m.unknown));
    assert_eq!(model_hint(&list, "claude-a"), None);

    let o = model_selection(&list, " alt-modell ");
    assert_eq!(o.len(), 3);
    assert_eq!((o[0].id.as_str(), o[0].unknown), ("alt-modell", true));
    assert!(
        model_hint(&list, "alt-modell")
            .unwrap()
            .render(Lang::De)
            .contains("alt-modell")
    );

    // Empty list or nothing stored: no hint, no extra row.
    assert!(model_selection(&list, "").len() == 2);
    assert_eq!(model_hint(&[], "x"), None);
    assert_eq!(model_hint(&list, ""), None);
}

#[test]
fn hand_typed_model_names_are_checked() {
    assert_eq!(
        model_name_read("  claude-sonnet-5-5 ").unwrap(),
        "claude-sonnet-5-5"
    );
    assert_eq!(model_name_read("").unwrap(), "");
    assert_eq!(model_name_read("a/b:c.1").unwrap(), "a/b:c.1");
    for bad in ["a b", "a\nb", &"x".repeat(201)] {
        assert!(model_name_read(bad).is_err());
    }
}

#[test]
fn the_summary_names_the_chosen_tool() {
    let mut s = Snapshot::default();
    assert!(!summary(&s)[4].text.render(Lang::De).contains("Codex"));
    s.endpoint.provider = Provider::Codex;
    s.endpoint.configured = true;
    let z = &summary(&s)[4];
    assert_eq!(z.tone, Tone::Problem);
    assert!(
        z.text.render(Lang::De).starts_with("Codex: "),
        "{}",
        z.text.render(Lang::De)
    );
}

#[test]
fn jira_line_names_the_kind_of_login() {
    let token = ServiceStatus {
        connected: true,
        kind: AuthKind::Token,
        ..Default::default()
    };
    let mut s = Snapshot {
        jira: token,
        ..Default::default()
    };
    let z = &summary(&s)[2];
    assert_eq!(
        (z.tone, z.name.render(Lang::De)),
        (Tone::Good, "Jira".to_string())
    );
    assert!(
        z.text.render(Lang::De).contains("mit API-Token"),
        "{}",
        z.text.render(Lang::De)
    );
    s.jira = oauth(true);
    let z = &summary(&s)[2];
    assert_eq!(z.tone, Tone::Good);
    assert!(
        z.text
            .render(Lang::De)
            .contains("über Atlassian angemeldet"),
        "{}",
        z.text.render(Lang::De)
    );
}

#[test]
fn jira_line_says_what_the_token_way_lacks() {
    let mut s = Snapshot::default();
    let z = &summary(&s)[2];
    assert_eq!(z.tone, Tone::Open);
    assert!(z.text.render(Lang::De).contains("API-Token"));
    s.setup.jira_site = "https://firma.atlassian.net".into();
    let z = &summary(&s)[2];
    assert!(
        z.text.render(Lang::De).contains("E-Mail-Adresse, Token"),
        "{}",
        z.text.render(Lang::De)
    );
    s.setup.jira_email = "a@b.de".into();
    let z = &summary(&s)[2];
    assert!(
        z.text.render(Lang::De).ends_with(": Token."),
        "{}",
        z.text.render(Lang::De)
    );
    // The way via the app is kept.
    let mut o = Snapshot::default();
    o.setup.atlassian_client_id = Some("id".into());
    let z = &summary(&o)[2];
    assert_eq!(z.tone, Tone::Problem);
    assert!(z.text.render(Lang::De).contains("Client-Secret"));
}

#[test]
fn first_start_counts_token_and_oauth_alike() {
    let from = ServiceStatus::default();
    let l = EndpointStatus::default();
    let e = Setup::default();
    for kind in [AuthKind::Token, AuthKind::OAuth] {
        let an = ServiceStatus {
            connected: true,
            kind,
            ..Default::default()
        };
        assert!(!nothing_set_up(&e, &an, &from, &l));
    }
}

#[test]
fn jira_test_texts_never_mention_a_token_value() {
    for u in [
        JiraCause::Ok,
        JiraCause::Details,
        JiraCause::Address,
        JiraCause::Token,
        JiraCause::Permission,
        JiraCause::Reachable,
        JiraCause::Other,
    ] {
        let t = jira_check_text(u, Some("Ada")).render(Lang::De);
        assert!(!t.is_empty());
        assert!(!t.contains("test-wert"));
    }
    assert!(
        jira_check_text(JiraCause::Ok, Some("Ada"))
            .render(Lang::De)
            .contains("kennt dich: Ada")
    );
    assert!(
        jira_check_text(JiraCause::Ok, None)
            .render(Lang::De)
            .ends_with("kennt dich.")
    );
}

#[test]
fn only_tokens_and_client_secrets_can_be_deleted() {
    for n in ["jira", "github", "atlassian-oauth", "github-oauth"] {
        assert!(key_deletable(n), "{n}");
    }
    for n in ["agent-key", "", "Jira"] {
        assert!(!key_deletable(n), "{n}");
    }
}

fn row(repo: &str, base: &str) -> (String, String, String) {
    (repo.into(), base.into(), String::new())
}

fn row_with(repo: &str, pattern: &str) -> (String, String, String) {
    (repo.into(), String::new(), pattern.into())
}

#[test]
fn branch_pattern_defaults_and_is_validated() {
    let a = agent_repos_read(
        &[row("a/b", ""), row_with("a/c", " feature/{ticket}-{slug} ")],
        "",
    )
    .unwrap();
    assert_eq!(a.repos[0].branch_pattern, "claude/{ticket}-{slug}");
    assert_eq!(a.repos[1].branch_pattern, "feature/{ticket}-{slug}");
    for bad in ["main", "feature/{slug}", "{x}/{ticket}", "a b/{ticket}"] {
        let e = agent_repos_read(&[row_with("a/b", bad)], "").unwrap_err();
        assert!(
            e.render(Lang::De).starts_with("a/b:"),
            "{}",
            e.render(Lang::De)
        );
    }
}

#[test]
fn agent_repos_come_from_rows() {
    let a = agent_repos_read(
        &[
            row("firma/app", ""),
            row("https://github.com/firma/web.git", "develop"),
            row("", ""),
        ],
        "firma/app",
    )
    .unwrap();
    assert_eq!(a.repos.len(), 2);
    assert_eq!(a.repos[0].base_branch, "main");
    assert_eq!(a.repos[1].repo, "firma/web");
    assert_eq!(a.default.as_deref(), Some("firma/app"));
    // No default is fine; an empty form clears everything.
    assert_eq!(
        agent_repos_read(&[row("a/b", "")], "").unwrap().default,
        None
    );
    assert_eq!(agent_repos_read(&[], "").unwrap(), Default::default());
}

#[test]
fn agent_repos_rows_with_mistakes_say_what_is_wrong() {
    for (rows, default, part) in [
        (vec![row("firma", "")], "", "Repo"),
        (vec![row("a/b", ""), row("a/b", "")], "", "doppelt"),
        (vec![row("a/b", "-x")], "", "Basis-Branch"),
        (vec![row("a/b", "")], "a/c", "Standard-Repo"),
    ] {
        let e = agent_repos_read(&rows, default).unwrap_err();
        assert!(e.render(Lang::De).contains(part), "{}", e.render(Lang::De));
    }
}

#[test]
fn public_url_is_checked_and_normalized() {
    assert_eq!(public_url_read(""), Ok(String::new()));
    assert_eq!(public_url_read("  "), Ok(String::new()));
    assert_eq!(
        public_url_read(" https://cockpit.example/ "),
        Ok("https://cockpit.example".into())
    );
    assert_eq!(
        public_url_read("https://a.example:8443/tunnel"),
        Ok("https://a.example:8443/tunnel".into())
    );
    for bad in [
        "http://cockpit.example",
        "cockpit.example",
        "https://",
        "https://a b.example",
        "https://u@cockpit.example",
        "https://cockpit.example/?x=1",
        "https://cockpit.example/#a",
    ] {
        assert!(public_url_read(bad).is_err(), "{bad}");
    }
}

#[test]
fn webhook_texts() {
    assert_eq!(
        webhook_target(Some("https://cockpit.example"), "/api/webhooks/github"),
        "https://cockpit.example/api/webhooks/github"
    );
    assert_eq!(
        webhook_target(None, "/api/webhooks/jira"),
        "<public address>/api/webhooks/jira"
    );
    assert!(
        webhook_received_text(None, None, 5)
            .render(Lang::De)
            .starts_with("Noch nichts")
    );
    assert_eq!(
        webhook_received_text(Some(0), Some("check_run"), 180_000).render(Lang::De),
        "Zuletzt empfangen vor 3 Minuten (check_run)."
    );
}

#[test]
fn webhook_keys_are_allowed_names() {
    assert!(key_name_allowed("github-webhook") && key_name_allowed("jira-webhook"));
    assert!(!key_deletable("github-webhook"));
}

#[test]
fn github_texts_never_name_a_token_and_the_ok_names_the_user() {
    use crate::api::GitHubCause;
    for c in [
        GitHubCause::Ok,
        GitHubCause::NotConnected,
        GitHubCause::Token,
        GitHubCause::Permission,
        GitHubCause::RateLimit,
        GitHubCause::Network,
        GitHubCause::Other,
    ] {
        let t = github_check_text(c, Some("ada")).render(Lang::De);
        assert!(!t.is_empty() && !t.contains("ghp_"), "{c:?}");
    }
    assert!(
        github_check_text(GitHubCause::Ok, Some("ada"))
            .render(Lang::De)
            .contains("als ada")
    );
    assert_eq!(
        github_check_text(GitHubCause::Ok, None).render(Lang::De),
        "GitHub antwortet."
    );
}

#[test]
fn the_repo_search_needs_every_word_and_ignores_case() {
    assert!(repo_matches("Firma/Web-Shop", ""));
    assert!(repo_matches("Firma/Web-Shop", "web"));
    assert!(repo_matches("Firma/Web-Shop", "firma SHOP"));
    assert!(!repo_matches("Firma/Web-Shop", "firma api"));
}

#[test]
fn a_repo_page_keeps_the_order_and_says_what_it_left_out() {
    let repos: Vec<String> = (0..REPOS_SHOWN + 20)
        .map(|i| format!("acme/app-{i:03}"))
        .chain(["acme/web".to_string()])
        .collect();
    let page = |q: &str| repo_page(&repos, |r| r.as_str(), q);

    // No search: the first ones in the given order, and the rest is counted.
    let all = page("");
    assert_eq!(all.shown.len(), REPOS_SHOWN);
    assert_eq!(all.shown[0], "acme/app-000");
    assert_eq!(all.matching, REPOS_SHOWN + 21);
    assert!(all.too_many());

    // The search runs over every entry, not only over the drawn ones.
    let late = page("WEB");
    assert_eq!(
        (late.shown.as_slice(), late.matching),
        (&repos[REPOS_SHOWN + 20..], 1)
    );
    assert!(!late.too_many());
    assert_eq!(page("acme app-11").matching, 10);

    // Exactly the limit is not "too many"; nothing found is an empty page.
    let exact = repo_page(&repos[..REPOS_SHOWN], |r| r.as_str(), "");
    assert_eq!((exact.shown.len(), exact.too_many()), (REPOS_SHOWN, false));
    let none = page("nirgends");
    assert_eq!(
        (none.shown.len(), none.matching, none.too_many()),
        (0, 0, false)
    );
}

#[test]
fn the_repo_summary_says_found_selected_and_the_search() {
    let de = |f, sh, sel, tr| repo_summary(f, sh, sel, tr).render(Lang::De);
    assert_eq!(de(23, 23, 2, false), "Gefunden: 23. Ausgewählt: 2.");
    assert_eq!(
        de(23, 4, 2, false),
        "Gefunden: 23. Ausgewählt: 2. Die Suche zeigt 4."
    );
    assert!(de(500, 500, 1, true).contains("noch mehr"));
}

fn lines(n: usize) -> Vec<String> {
    (1..=n).map(|i| format!("Schritt {i}")).collect()
}

#[test]
fn collapsed_log_shows_only_the_last_five_lines() {
    let l = lines(12);
    assert_eq!(
        log_visible(&l, false),
        "Schritt 8\nSchritt 9\nSchritt 10\nSchritt 11\nSchritt 12"
    );
    assert_eq!(log_visible(&l, true).lines().count(), 12);
    assert_eq!(log_hidden(&l), 7);
}

#[test]
fn short_log_is_shown_whole_and_empty_log_is_empty() {
    assert_eq!(
        log_visible(&lines(3), false),
        "Schritt 1\nSchritt 2\nSchritt 3"
    );
    assert_eq!(log_visible(&[], false), "");
    assert_eq!(log_hidden(&lines(5)), 0);
}

#[test]
fn jira_shows_the_connected_way_first_otherwise_the_token() {
    let status = |connected, kind| ServiceStatus {
        connected,
        kind,
        ..Default::default()
    };
    assert_eq!(
        jira_default_method(&status(true, AuthKind::OAuth), false),
        AuthKind::OAuth
    );
    assert_eq!(
        jira_default_method(&status(true, AuthKind::Token), true),
        AuthKind::Token,
        "a connected token wins over a leftover client ID"
    );
    assert_eq!(
        jira_default_method(&status(false, AuthKind::Token), false),
        AuthKind::Token
    );
    assert_eq!(
        jira_default_method(&status(false, AuthKind::Token), true),
        AuthKind::OAuth,
        "OAuth was started"
    );
}

#[test]
fn github_summary_says_when_repos_are_hidden_or_the_sign_in_ran_out() {
    use crate::api::{GitHubAccess, RepoSight, RepoVisibility};
    let mut s = Snapshot {
        github: oauth(true),
        ..Default::default()
    };
    s.setup.github_repos = vec!["acme/app".into()];
    s.setup.github_client_id = Some("Iv1.dummy".into());
    assert_eq!(summary(&s)[3].tone, Tone::Good);
    // Everything visible: still fine.
    let sight = |v| GitHubAccess {
        connected: true,
        via_app: true,
        repos: vec![RepoSight {
            repo: "acme/app".into(),
            visibility: v,
        }],
        ..Default::default()
    };
    s.github_access = Some(sight(RepoVisibility::Visible));
    assert_eq!(summary(&s)[3].tone, Tone::Good);
    // One repo the app cannot see: connected, but a problem that names the repo.
    s.github_access = Some(sight(RepoVisibility::NotVisible));
    let z = &summary(&s)[3];
    assert_eq!(z.tone, Tone::Problem);
    assert!(
        z.text.render(Lang::De).contains("acme/app"),
        "{}",
        z.text.render(Lang::De)
    );
    // An expired sign-in without a token is not "not set up".
    let mut s = Snapshot {
        github: ServiceStatus {
            expired: true,
            ..Default::default()
        },
        ..Default::default()
    };
    s.setup.github_client_id = Some("Iv1.dummy".into());
    let z = &summary(&s)[3];
    assert_eq!(z.tone, Tone::Problem);
    assert!(
        z.text.render(Lang::De).contains("abgelaufen"),
        "{}",
        z.text.render(Lang::De)
    );
}

#[test]
fn the_summary_reflects_only_the_chosen_ticket_source() {
    let steps = |from| {
        let mut s = Snapshot::default();
        s.setup.ticket_provider = from;
        summary(&s).into_iter().map(|z| z.step).collect::<Vec<_>>()
    };
    assert_eq!(
        steps(crate::TicketProvider::Jira),
        [
            Step::Container,
            Step::Source,
            Step::Jira,
            Step::GitHub,
            Step::Model
        ]
    );
    assert_eq!(
        steps(crate::TicketProvider::GitHubProjects),
        [
            Step::Container,
            Step::Source,
            Step::GitHub,
            Step::Projects,
            Step::Model
        ]
    );
    assert_eq!(
        steps(crate::TicketProvider::OpenProject),
        [
            Step::Container,
            Step::Source,
            Step::OpenProject,
            Step::GitHub,
            Step::Model
        ]
    );
    // The source line names the choice.
    let mut s = Snapshot::default();
    s.setup.ticket_provider = crate::TicketProvider::GitHubProjects;
    assert!(
        summary(&s)[1]
            .text
            .render(Lang::De)
            .starts_with("GitHub Projects")
    );
    assert!(
        summary(&s)[1]
            .text
            .render(Lang::En)
            .starts_with("GitHub Projects")
    );
}

#[test]
fn key_header_names_are_http_tokens() {
    assert_eq!(key_header_read(" apikey ").unwrap(), "apikey");
    assert_eq!(key_header_read("X-Api-Key").unwrap(), "X-Api-Key");
    assert_eq!(key_header_read("").unwrap(), "");
    for bad in ["api key", "key:", "a\nb", "Schlüssel", &"a".repeat(101)] {
        assert!(key_header_read(bad).is_err(), "{bad}");
    }
}

#[test]
fn gateway_decides_how_the_key_travels() {
    assert_eq!(Gateway::Standard.key_header(Some("apikey")), None);
    assert_eq!(Gateway::Kong.key_header(None).as_deref(), Some("apikey"));
    assert_eq!(
        Gateway::Kong.key_header(Some("  ")).as_deref(),
        Some("apikey")
    );
    assert_eq!(
        Gateway::Kong.key_header(Some("X-Team-Key")).as_deref(),
        Some("X-Team-Key")
    );
    assert_eq!(Gateway::from_id(" Kong "), Some(Gateway::Kong));
    assert_eq!(Gateway::from_id("x"), None);
    let g: Gateway = serde_json::from_str("\"something-new\"").unwrap();
    assert_eq!(g, Gateway::Standard);
}

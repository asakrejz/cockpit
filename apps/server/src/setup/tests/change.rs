use super::*;
use cockpit_core::api::Gateway;
use cockpit_i18n::Lang;

#[test]
fn change_keeps_comments_and_other_values() {
    let (updated, c) = change(WITH_COMMENTS, &change_github(&["firma/app", "firma/web"])).unwrap();
    assert!(updated.contains("# Meine Einstellungen"), "{updated}");
    assert!(updated.contains("port = 8787 # Standard"), "{updated}");
    assert!(
        updated.contains("# Diese Repos gleicht Cockpit ab"),
        "{updated}"
    );
    assert!(updated.contains("# alt"), "{updated}");
    assert_eq!(c.github.unwrap().repos, vec!["firma/app", "firma/web"]);
}

#[test]
fn change_puts_sections_in_a_empty_file_at() {
    let a = ConfigChange {
        atlassian: Some(ClientInput {
            client_id: " 7dNimh ".into(),
        }),
        github_oauth: Some(ClientInput {
            client_id: "Iv23li".into(),
        }),
        jira: Some(JiraInput {
            projects: Some(vec!["bau".into(), "web".into()]),
            ..Default::default()
        }),
        endpoint: Some(EndpointInput {
            provider: Some(Provider::ClaudeAgentSdk),
            url: Some("localhost:4000/".into()),
            model: Some("claude-sonnet-5-5".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (updated, c) = change("", &a).unwrap();
    assert_eq!(c.atlassian.unwrap().client_id, "7dNimh");
    assert_eq!(c.github_oauth.unwrap().client_id, "Iv23li");
    assert_eq!(c.jira.unwrap().projects, vec!["BAU", "WEB"]);
    let l = c.endpoint.unwrap();
    assert_eq!(l.url.as_deref(), Some("http://localhost:4000"));
    assert_eq!(l.model.as_deref(), Some("claude-sonnet-5-5"));
    assert!(updated.contains("[agent.endpoint]"), "{updated}");
    assert!(
        updated.contains("provider = \"claude-agent-sdk\""),
        "{updated}"
    );
    // The result is readable again as at start.
    assert!(Config::parse(Some(&updated), |_| None).is_ok());
}

#[test]
fn change_keeps_agent_values_and_comments_when_only_the_model_changes() {
    let start = "[agent]\ncontainer = \"podman\" # meins\nrepo = \"firma/app\"\n[agent.endpoint]\nurl = \"http://a:1\"\nmodel = \"old-model\"\n";
    let a = ConfigChange {
        endpoint: Some(EndpointInput {
            model: Some("new-model".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (updated, c) = change(start, &a).unwrap();
    assert!(
        updated.contains("container = \"podman\" # meins"),
        "{updated}"
    );
    let e = c.endpoint.unwrap();
    assert_eq!(e.url.as_deref(), Some("http://a:1"));
    assert_eq!(e.model.as_deref(), Some("new-model"));
    assert_eq!(c.container.as_deref(), Some("podman"));
    assert_eq!(c.agent_repo.as_deref(), Some("firma/app"));
    // The result is stable: a second change does not move anything.
    assert_eq!(change(&updated, &a).unwrap().0, updated);
}

#[test]
fn change_refuses_a_file_with_names_that_do_not_exist_and_names_the_key() {
    for (old, key) in [
        ("[litellm]\nurl = \"http://x:9\"\n", "litellm"),
        ("[agent]\nanbieter = \"codex\"\n", "anbieter"),
        ("[agent.endpunkt]\nurl = \"http://a:1\"\n", "endpunkt"),
        ("[agent.endpoint]\nmodell = \"m\"\n", "modell"),
    ] {
        let a = ConfigChange {
            endpoint: Some(EndpointInput::default()),
            ..Default::default()
        };
        let m = change(old, &a).unwrap_err();
        for lang in [cockpit_i18n::Lang::De, cockpit_i18n::Lang::En] {
            assert!(m.render(lang).contains(key), "{old}: {}", m.render(lang));
        }
    }
}

#[test]
fn change_switches_on_direct_without_address() {
    let start = "[agent.endpoint]\nurl = \"http://a:1\"\nmodel = \"m\"\n";
    let a = ConfigChange {
        endpoint: Some(EndpointInput {
            provider: Some(Provider::ClaudeAgentSdk),
            url: Some(String::new()),
            model: Some("claude-opus-5-5".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (updated, c) = change(start, &a).unwrap();
    assert!(!updated.contains("url"), "{updated}");
    let e = c.endpoint.unwrap();
    assert_eq!((e.url, e.model.as_deref()), (None, Some("claude-opus-5-5")));
    // Claude Code and Codex can be entered like the SDK.
    let a = ConfigChange {
        endpoint: Some(EndpointInput {
            provider: Some(Provider::Codex),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(change("", &a).unwrap().1.provider, Provider::Codex);
}

#[test]
fn change_stores_the_kong_gateway_and_its_key_header() {
    let kong = |gateway, key_header: Option<&str>| ConfigChange {
        endpoint: Some(EndpointInput {
            url: Some("https://gateway.example.test/acme-route/".into()),
            gateway: Some(gateway),
            key_header: key_header.map(str::to_string),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (text, c) = change("", &kong(Gateway::Kong, Some(" X-Team-Key "))).unwrap();
    assert!(text.contains("gateway = \"kong\""), "{text}");
    assert!(text.contains("key_header = \"X-Team-Key\""), "{text}");
    let e = c.endpoint.unwrap();
    assert_eq!(
        e.url.as_deref(),
        Some("https://gateway.example.test/acme-route")
    );
    assert_eq!(e.key_header().as_deref(), Some("X-Team-Key"));
    // An empty header goes back to the default of the gateway.
    let (text, c) = change(&text, &kong(Gateway::Kong, Some(""))).unwrap();
    assert!(!text.contains("key_header"), "{text}");
    assert_eq!(c.endpoint.unwrap().key_header().as_deref(), Some("apikey"));
    // Standard removes both keys.
    let (text, c) = change(&text, &kong(Gateway::Standard, None)).unwrap();
    assert!(
        !text.contains("gateway =") && !text.contains("key_header"),
        "{text}"
    );
    assert_eq!(c.endpoint.unwrap().key_header(), None);
    // A header name that is not a header name is refused, and so is a header without Kong.
    assert!(change("", &kong(Gateway::Kong, Some("a b"))).is_err());
    assert!(change("", &kong(Gateway::Standard, Some("apikey"))).is_err());
}

#[test]
fn change_removes_with_empty_evaluate() {
    let start = "[atlassian]\nclient_id = \"x\"\n[agent.endpoint]\nurl = \"http://a:1\"\nmodel = \"m\"\n[github]\nrepos = [\"a/b\"]\n";
    let a = ConfigChange {
        atlassian: Some(ClientInput::default()),
        endpoint: Some(EndpointInput {
            url: Some(String::new()),
            model: Some(String::new()),
            ..Default::default()
        }),
        github: Some(GitHubInput::default()),
        ..Default::default()
    };
    let (updated, c) = change(start, &a).unwrap();
    assert!(c.atlassian.is_none() && c.endpoint.is_none());
    assert!(!updated.contains("agent"), "{updated}");
    assert!(c.github.is_none(), "{updated}");
}

#[test]
fn change_checks_like_the_start() {
    // Jira without OAuth needs site and email.
    let only_projects = ConfigChange {
        jira: Some(JiraInput {
            projects: Some(vec!["BAU".into()]),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(change("", &only_projects).is_err());
    let token = ConfigChange {
        jira: Some(JiraInput {
            site: Some("firma".into()),
            email: Some("ich@firma.example".into()),
            projects: None,
        }),
        ..Default::default()
    };
    let (_, c) = change("", &token).unwrap();
    let j = c.jira.unwrap();
    assert_eq!(j.site, "https://firma.atlassian.net");
    assert_eq!(j.email, "ich@firma.example");

    for bad in [
        change_github(&["kein-repo"]),
        ConfigChange {
            jira: Some(JiraInput {
                email: Some("keine-adresse".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        ConfigChange {
            endpoint: Some(EndpointInput {
                url: Some("ftp://x".into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        ConfigChange {
            github_oauth: Some(ClientInput {
                client_id: "mit leerzeichen".into(),
            }),
            ..Default::default()
        },
    ] {
        assert!(change("", &bad).is_err(), "{bad:?}");
    }
    // A broken file is not overwritten.
    assert!(change("port = [", &change_github(&["a/b"])).is_err());
}

#[test]
fn write_is_atomic_and_leaves_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("unter").join("config.toml");
    atomic_write(&path, "a = 1\n").unwrap();
    atomic_write(&path, "a = 2\n").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "a = 2\n");
    let left: Vec<_> = std::fs::read_dir(path.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left.len(), 1, "{left:?}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}

#[test]
fn change_writes_agent_repos_and_keeps_the_rest_of_agent() {
    let old = "[agent]\ncontainer = \"podman\" # meins\nrepo = \"alt/repo\"\n";
    let (updated, c) = change(old, &agent_repos_change()).unwrap();
    assert!(
        updated.contains("container = \"podman\" # meins"),
        "{updated}"
    );
    assert!(updated.contains("[[agent.repos]]"), "{updated}");
    assert_eq!(c.agent_repo.as_deref(), Some("firma/app"));
    assert_eq!(c.agent_repos.len(), 2);
    assert_eq!(c.agent_repos[1].base_branch, "develop");
    // Writing again gives the same file, and an empty list removes everything.
    let (again, _) = change(&updated, &agent_repos_change()).unwrap();
    assert_eq!(again, updated);
    let none = ConfigChange {
        agent_repos: Some(Default::default()),
        ..Default::default()
    };
    let (cleared, c) = change(&updated, &none).unwrap();
    assert!(
        !cleared.contains("repos") && !cleared.contains("repo ="),
        "{cleared}"
    );
    assert!(c.agent_repos.is_empty() && c.agent_repo.is_none());
    assert!(cleared.contains("container"));
}

#[test]
fn change_rejects_a_default_outside_the_list() {
    use cockpit_core::AgentRepo;
    use cockpit_core::api::AgentReposInput;
    let outside = ConfigChange {
        agent_repos: Some(AgentReposInput {
            repos: vec![AgentRepo::new("a/b")],
            default: Some("c/d".into()),
        }),
        ..Default::default()
    };
    assert!(
        change("", &outside)
            .unwrap_err()
            .render(Lang::De)
            .contains("Standard-Repo")
    );
}

#[test]
fn change_writes_the_server_section_and_keeps_the_rest() {
    use cockpit_core::api::WebhooksInput;
    let a = ConfigChange {
        webhooks: Some(WebhooksInput {
            enabled: Some(true),
            public_url: Some(" https://cockpit.example/ ".into()),
        }),
        ..Default::default()
    };
    let (updated, c) = change(WITH_COMMENTS, &a).unwrap();
    assert!(updated.contains("# Meine Einstellungen"), "{updated}");
    assert!(updated.contains("webhooks = true"), "{updated}");
    assert!(
        updated.contains("public_url = \"https://cockpit.example\""),
        "{updated}"
    );
    assert!(c.webhooks);
    assert_eq!(c.public_url.as_deref(), Some("https://cockpit.example"));
    // Switch off, remove the address: the section stays with `webhooks = false` only.
    let off = ConfigChange {
        webhooks: Some(WebhooksInput {
            enabled: Some(false),
            public_url: Some(String::new()),
        }),
        ..Default::default()
    };
    let (updated, c) = change(&updated, &off).unwrap();
    assert!(!c.webhooks && c.public_url.is_none(), "{updated}");
    assert!(!updated.contains("public_url"), "{updated}");
    // A bad address is refused and nothing is written.
    let bad = ConfigChange {
        webhooks: Some(WebhooksInput {
            enabled: None,
            public_url: Some("http://cockpit.example".into()),
        }),
        ..Default::default()
    };
    assert!(change(WITH_COMMENTS, &bad).is_err());
}

const OLD_GITHUB: &str = "[github]\n# nur lesen\napi_url = \"https://ghe.example/api/v3\"\nrepos = [\"firma/app\", \"firma/alt\"]\n\n[agent]\nrepo = \"firma/app\"\n";

#[test]
fn an_old_config_with_github_repos_still_reads_and_syncs() {
    let c = Config::parse(Some(OLD_GITHUB), |_| None).unwrap();
    assert_eq!(c.github.unwrap().repos, ["firma/app", "firma/alt"]);
    assert!(c.agent_repos.is_empty());
    assert_eq!(c.agent_repo.as_deref(), Some("firma/app"));
}

#[test]
fn agent_repos_alone_are_also_the_repos_of_the_sync() {
    let text = "[[agent.repos]]\nrepo = \"firma/web\"\n\n[[agent.repos]]\nrepo = \"firma/app\"\nbase_branch = \"develop\"\n";
    let c = Config::parse(Some(text), |_| None).unwrap();
    let g = c.github.unwrap();
    assert_eq!(g.repos, ["firma/web", "firma/app"]);
    assert_eq!(g.api_url, crate::config::DEFAULT_GITHUB_API);
    // Both spellings together: no duplicates.
    let both = format!("[github]\nrepos = [\"firma/app\", \"firma/zusatz\"]\n\n{text}");
    let c = Config::parse(Some(&both), |_| None).unwrap();
    assert_eq!(
        c.github.unwrap().repos,
        ["firma/app", "firma/zusatz", "firma/web"]
    );
}

#[test]
fn saving_the_list_keeps_the_watched_repos_of_the_github_section() {
    use cockpit_core::AgentRepo;
    use cockpit_core::api::AgentReposInput;
    let a = ConfigChange {
        agent_repos: Some(AgentReposInput {
            repos: vec![
                AgentRepo::new("firma/app"),
                AgentRepo {
                    base_branch: "develop".into(),
                    ..AgentRepo::new("firma/neu")
                },
            ],
            default: Some("firma/app".into()),
        }),
        ..Default::default()
    };
    let (text, c) = change(OLD_GITHUB, &a).unwrap();
    // The watched repos of `[github]` are a list of their own and stay, with the address.
    assert!(text.contains("repos = [\"firma/app\""), "{text}");
    assert!(text.contains("api_url = \"https://ghe.example/api/v3\""));
    assert!(text.contains("[[agent.repos]]") && text.contains("# nur lesen"));
    let g = c.github.unwrap();
    assert_eq!(g.api_url, "https://ghe.example/api/v3");
    assert!(g.repos.contains(&"firma/neu".to_string()), "{:?}", g.repos);
    // The written file reads back the same.
    let again = Config::parse(Some(&text), |_| None).unwrap();
    assert_eq!(again.agent_repos, c.agent_repos);
    assert_eq!(again.agent_repos[1].base_branch, "develop");
    assert_eq!(again.github.unwrap().repos, g.repos);
}

#[test]
fn a_repo_stored_on_first_use_is_not_watched_and_reads_back() {
    use cockpit_core::AgentRepo;
    use cockpit_core::api::AgentReposInput;
    let a = ConfigChange {
        agent_repos: Some(AgentReposInput {
            repos: vec![AgentRepo {
                base_branch: "develop".into(),
                watch: false,
                ..AgentRepo::new("firma/neu")
            }],
            default: None,
        }),
        ..Default::default()
    };
    let (text, c) = change("", &a).unwrap();
    assert!(text.contains("watch = false"), "{text}");
    assert!(!c.agent_repos[0].watch);
    assert!(c.github.is_none(), "stored settings do not widen the sync");
    assert_eq!(c.agent_repos[0].base_branch, "develop");
}

#[test]
fn choosing_the_watched_repos_unwatches_the_entries_that_left_the_list() {
    let start = "[github]\nrepos = [\"firma/app\"]\n[[agent.repos]]\nrepo = \"firma/web\"\n";
    let before = Config::parse(Some(start), |_| None).unwrap();
    assert_eq!(before.github.unwrap().repos, ["firma/app", "firma/web"]);
    let a = ConfigChange {
        github: Some(cockpit_core::api::GitHubInput {
            repos: vec!["firma/app".into()],
        }),
        ..Default::default()
    };
    let (text, c) = change(start, &a).unwrap();
    assert!(text.contains("watch = false"), "{text}");
    assert_eq!(c.github.unwrap().repos, ["firma/app"]);
    assert_eq!(c.agent_repos[0].repo, "firma/web");
}

#[test]
fn a_branch_pattern_is_written_only_when_it_is_not_the_default() {
    use cockpit_core::AgentRepo;
    use cockpit_core::api::AgentReposInput;
    let a = ConfigChange {
        agent_repos: Some(AgentReposInput {
            repos: vec![
                AgentRepo::new("firma/app"),
                AgentRepo {
                    branch_pattern: "{type}/{ticket}-{slug}".into(),
                    ..AgentRepo::new("firma/web")
                },
            ],
            default: None,
        }),
        ..Default::default()
    };
    let (text, c) = change("", &a).unwrap();
    assert_eq!(text.matches("branch_pattern").count(), 1, "{text}");
    assert!(text.contains("branch_pattern = \"{type}/{ticket}-{slug}\""));
    assert_eq!(c.agent_repos[0].branch_pattern, "claude/{ticket}-{slug}");
    assert_eq!(c.agent_repos[1].branch_pattern, "{type}/{ticket}-{slug}");
}

#[test]
fn saving_an_invalid_branch_pattern_is_refused_and_writes_nothing() {
    use cockpit_core::AgentRepo;
    use cockpit_core::api::AgentReposInput;
    for bad in ["main", "feature/{slug}", "{ticket}{slug}", "a b/{ticket}"] {
        let a = ConfigChange {
            agent_repos: Some(AgentReposInput {
                repos: vec![AgentRepo {
                    branch_pattern: bad.into(),
                    ..AgentRepo::new("firma/web")
                }],
                default: None,
            }),
            ..Default::default()
        };
        assert!(change("", &a).is_err(), "{bad}");
    }
}

#[test]
fn saving_an_empty_list_removes_both_places() {
    use cockpit_core::api::AgentReposInput;
    let a = ConfigChange {
        agent_repos: Some(AgentReposInput::default()),
        ..Default::default()
    };
    let (text, c) = change(
        "[github]\nrepos = [\"firma/app\"]\n[agent]\nrepo = \"firma/app\"\n",
        &a,
    )
    .unwrap();
    // Only the entries of the agent go; the watched repos of `[github]` stay.
    assert!(
        !text.contains("[agent]") && text.contains("firma/app"),
        "{text}"
    );
    assert!(c.agent_repos.is_empty());
    assert_eq!(c.github.unwrap().repos, ["firma/app"]);
}

#[test]
fn removing_the_client_id_deletes_the_section_from_the_file() {
    let start = "[atlassian]\nclient_id = \"old\"\nsite = \"firma\"\n\n# my notes\n[github]\nrepos = [\"a/b\"]\n";
    let a = ConfigChange {
        atlassian: Some(ClientInput::default()),
        ..Default::default()
    };
    let (updated, c) = change(start, &a).unwrap();
    assert!(c.atlassian.is_none());
    assert!(
        !updated.contains("atlassian")
            && !updated.contains("client_id")
            && !updated.contains("firma"),
        "{updated}"
    );
    assert!(
        updated.contains("# my notes") && updated.contains("repos"),
        "{updated}"
    );
    // The file still reads at the next start (`deny_unknown_fields`).
    assert!(Config::parse(Some(&updated), |_| None).is_ok());
    // Removing it twice is no error.
    let (again, _) = change(&updated, &a).unwrap();
    assert_eq!(again, updated);
}

#[test]
fn changing_the_client_id_keeps_the_site_and_removing_the_site_works() {
    let start = "[atlassian]\nclient_id = \"old\"\nsite = \"firma\"\n";
    let new_id = ConfigChange {
        atlassian: Some(ClientInput {
            client_id: "new".into(),
        }),
        ..Default::default()
    };
    let (updated, c) = change(start, &new_id).unwrap();
    let a = c.atlassian.unwrap();
    assert_eq!(
        (a.client_id.as_str(), a.site.as_deref()),
        ("new", Some("firma"))
    );
    assert!(!updated.contains("old"), "{updated}");

    let no_site = ConfigChange {
        atlassian_site: Some(String::new()),
        ..Default::default()
    };
    let (updated, c) = change(&updated, &no_site).unwrap();
    assert_eq!(c.atlassian.unwrap().site, None);
    assert!(!updated.contains("site"), "{updated}");

    let site = ConfigChange {
        atlassian_site: Some(" Firma Eins ".into()),
        ..Default::default()
    };
    let (updated, c) = change(&updated, &site).unwrap();
    assert_eq!(c.atlassian.unwrap().site.as_deref(), Some("Firma Eins"));
    assert!(updated.contains("site = \"Firma Eins\""), "{updated}");
}

#[test]
fn a_site_without_a_client_id_is_refused() {
    let a = ConfigChange {
        atlassian_site: Some("firma".into()),
        ..Default::default()
    };
    assert!(change("", &a).is_err());
    // Removing a site that is not there is fine.
    let none = ConfigChange {
        atlassian_site: Some(String::new()),
        ..Default::default()
    };
    assert_eq!(change("", &none).unwrap().0, "");
}

#[test]
fn change_writes_the_chosen_sign_in_method_and_reads_it_back() {
    use cockpit_core::AuthChoice;
    let a = ConfigChange {
        github_auth: Some(AuthChoice::Token),
        jira_auth: Some(AuthChoice::OAuth),
        atlassian: Some(ClientInput {
            client_id: "7dNimh".into(),
        }),
        ..Default::default()
    };
    let (updated, c) = change("[github]\n# mine\nrepos = [\"acme/app\"]\n", &a).unwrap();
    assert!(updated.contains("auth = \"token\""), "{updated}");
    assert!(updated.contains("# mine"), "{updated}");
    assert_eq!(c.github_auth, Some(AuthChoice::Token));
    assert_eq!(c.jira_auth, Some(AuthChoice::OAuth));
    assert_eq!(c.github.unwrap().repos, vec!["acme/app"]);
    // Changing it again replaces the value; a file without the key reads as no choice.
    let b = ConfigChange {
        github_auth: Some(AuthChoice::OAuth),
        ..Default::default()
    };
    let (updated, c) = change(&updated, &b).unwrap();
    assert_eq!(c.github_auth, Some(AuthChoice::OAuth));
    assert_eq!(updated.matches("auth = \"oauth\"").count(), 2, "{updated}");
    let (_, c) = change("", &ConfigChange::default()).unwrap();
    assert_eq!((c.github_auth, c.jira_auth), (None, None));
}

#[test]
fn an_unknown_sign_in_method_in_the_file_is_an_error() {
    assert!(Config::parse(Some("[github]\nauth = \"magic\"\n"), |_| None).is_err());
}

#[test]
fn github_projects_are_written_in_place_and_checked() {
    use cockpit_core::api::GitHubProjectsInput;
    let input = |projects: &[&str]| ConfigChange {
        github_projects: Some(GitHubProjectsInput {
            projects: Some(projects.iter().map(|s| (*s).to_string()).collect()),
            ..Default::default()
        }),
        ..Default::default()
    };
    let (text, config) = change(WITH_COMMENTS, &input(&["acme/3", " mkeller/1 "])).unwrap();
    assert!(
        text.contains("# Diese Repos gleicht Cockpit ab"),
        "other comments stay"
    );
    assert!(text.contains("[github_projects]") && !text.contains("[tickets]"));
    assert_eq!(config.github_projects.unwrap().projects.len(), 2);
    // An empty field name removes the choice; a malformed project is refused and nothing is written.
    let cleared = ConfigChange {
        github_projects: Some(GitHubProjectsInput {
            team_field: Some("  ".into()),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert!(change(&text, &cleared).is_ok());
    assert!(change(WITH_COMMENTS, &input(&["not a project"])).is_err());
}

#[test]
fn the_ticket_provider_is_written_to_its_own_section() {
    use cockpit_core::TicketProvider;
    let choose = |provider| ConfigChange {
        ticket_provider: Some(provider),
        ..Default::default()
    };
    let with_projects = "[github_projects]\nprojects = [\"acme/3\"]\n";
    let (text, config) = change(with_projects, &choose(TicketProvider::GitHubProjects)).unwrap();
    assert!(
        text.contains("[tickets]\nprovider = \"github_projects\""),
        "{text}"
    );
    assert_eq!(config.ticket_provider, TicketProvider::GitHubProjects);
    // Switching changes only the choice: the projects stay.
    let (text, config) = change(&text, &choose(TicketProvider::Jira)).unwrap();
    assert!(text.contains("provider = \"jira\""), "{text}");
    assert_eq!(text.matches("[tickets]").count(), 1);
    assert_eq!(config.ticket_provider, TicketProvider::Jira);
    assert_eq!(config.github_projects.unwrap().projects.len(), 1);
}

#[test]
fn every_save_leaves_out_the_projects_key_of_an_agent_repo() {
    let old = "[[agent.repos]]\nrepo = \"firma/web\"\nprojects = [\"WEB\"]\nbase_branch = \"develop\"\n\
               [[agent.repos]]\nrepo = \"firma/app\"\nprojects = [\"BAU\", \"X\"]\n";
    // Saving the repo list.
    let repos = ConfigChange {
        agent_repos: Some(cockpit_core::api::AgentReposInput {
            repos: vec![
                cockpit_core::AgentRepo {
                    base_branch: "develop".into(),
                    ..cockpit_core::AgentRepo::new("firma/web")
                },
                cockpit_core::AgentRepo::new("firma/app"),
            ],
            default: None,
        }),
        ..Default::default()
    };
    let (updated, c) = change(old, &repos).unwrap();
    assert!(!updated.contains("projects"), "{updated}");
    assert_eq!(c.agent_repos[0].base_branch, "develop");
    // Saving something else leaves the entries as they are, apart from that key.
    let webhooks = ConfigChange {
        webhooks: Some(cockpit_core::api::WebhooksInput {
            enabled: Some(false),
            public_url: None,
        }),
        ..Default::default()
    };
    let (updated, c) = change(old, &webhooks).unwrap();
    assert!(!updated.contains("projects"), "{updated}");
    assert!(updated.contains("base_branch = \"develop\""), "{updated}");
    assert_eq!(c.agent_repos.len(), 2);
}

#[test]
fn openproject_is_written_in_place_checked_and_removed_when_emptied() {
    use cockpit_core::TicketProvider;
    use cockpit_core::api::OpenProjectInput;
    let input = |url: Option<&str>, projects: Option<&[&str]>| ConfigChange {
        openproject: Some(OpenProjectInput {
            url: url.map(str::to_string),
            projects: projects.map(|p| p.iter().map(|e| e.to_string()).collect()),
        }),
        ..Default::default()
    };
    let (text, config) = change(
        "# mine\n",
        &input(
            Some(" https://op.acme.example/ "),
            Some(&["demo, web", "demo"]),
        ),
    )
    .unwrap();
    assert!(
        text.contains("[openproject]\nurl = \"https://op.acme.example\""),
        "{text}"
    );
    let o = config.openproject.unwrap();
    assert_eq!(
        (o.url.as_str(), o.projects.as_slice()),
        (
            "https://op.acme.example",
            ["demo".to_string(), "web".to_string()].as_slice()
        )
    );
    // Choosing the provider only changes the choice.
    let (text, config) = change(
        &text,
        &ConfigChange {
            ticket_provider: Some(TicketProvider::OpenProject),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(config.ticket_provider, TicketProvider::OpenProject);
    assert!(text.contains("provider = \"openproject\""), "{text}");
    // A bad address or id is refused and nothing is written.
    assert!(change(&text, &input(Some("http://op.acme.example"), None)).is_err());
    assert!(change(&text, &input(None, Some(&["bad id"]))).is_err());
    // Without url and projects the section is gone.
    let (text, _) = change(
        "[openproject]\nurl = \"https://op.acme.example\"\n",
        &input(Some(""), None),
    )
    .unwrap();
    assert!(!text.contains("[openproject]"), "{text}");
}

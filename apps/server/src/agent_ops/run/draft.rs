//! A ticket draft in a container: clone the repo, let the agent read it and take its proposal.
//! The clone is mounted read-only and nothing is ever pushed from it.

use cockpit_i18n::{Msg, msg};

use super::prepare::job_write;
use super::*;

pub(super) async fn run_draft(
    state: &AppState,
    key: &str,
    rx: &mut mpsc::UnboundedReceiver<RunControl>,
    info: &Arc<Mutex<Info>>,
    created: &mut Option<(PathBuf, String)>,
) -> End {
    let ws: Workspace = state.inner.live.copy();
    let Some(draft) = ws.draft_by_key(key) else {
        return End::Quiet;
    };
    let access = match access_now(state).await {
        Ok(a) => a,
        Err(m) => return End::Error(m),
    };
    let secret = secrets_of(&access);
    let secret_refs: Vec<&str> = secret.iter().map(String::as_str).collect();

    let repo = draft.checkout.repo.clone();
    if !state.repo_usable(&repo) {
        return End::Error(msg!(ServerAgentRepoNotAllowed, repo = &repo));
    }
    let base_dir = state.agent_dir().join("runs").join(agent_run::run_dir(key));
    let clone = base_dir.join("draft");
    let url = agent_git::clone_url(&access.git_base, &repo);
    let (target, token, branch) = (
        clone.clone(),
        access.github.clone(),
        draft.checkout.base_branch.clone(),
    );
    let cloned = tokio::task::spawn_blocking(move || {
        let _ = std::fs::remove_dir_all(&target);
        if let Some(p) = target.parent() {
            std::fs::create_dir_all(p)
                .map_err(|e| msg!(ServerRunDirNotCreatable, error = e.to_string()))?;
        }
        agent_git::clone_for_review(&url, &target, Some(&token), &branch)
    })
    .await;
    match cloned {
        Ok(Ok(_)) => {}
        // The git errors are redacted where they are made.
        Ok(Err(m)) => return End::Error(msg!(ServerRunCloneFailed, repo = &repo, reason = m)),
        Err(_) => return End::Error(msg!(ServerRunInternalClone)),
    }

    let job_dir = base_dir.join(format!("job-{}", Mode::Draft.id()));
    let mut job = agent_run::draft_job(&ws, draft);
    // A pasted log in the description may hold one of our keys.
    let text = agent_git::redact(&job["draft"].to_string(), &secret_refs);
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
        job["draft"] = v;
    }
    if let Err(e) = job_write(&job_dir, &job) {
        return End::Error(msg!(ServerRunJobNotWritable, error = e.to_string()));
    }

    let mut container =
        match container_start(&access, key, Mode::Draft, &clone, &job_dir, created).await {
            Ok(c) => c,
            Err(m) => return End::Error(m),
        };
    report_started(state, key, msg!(ServerRunModeDraft), &access).await;

    let allowed_s = state
        .inner
        .settings
        .run_seconds
        .unwrap_or_else(|| allowed_seconds(ws.limits.run_minutes, 0));
    let watched = watch(state, key, Mode::Draft, rx, info, &mut container, allowed_s).await;
    if watched.quiet || watched.too_much.is_some() {
        halt(&mut container, Mode::Draft, &clone).await;
        return watched.too_much.map_or(End::Quiet, End::Error);
    }
    let code = exit_code(&mut container).await;
    match watched.result {
        Some((text, _)) => End::Done(Msg::raw(agent_git::redact(&text, &secret_refs))),
        None => End::Error(exit_reason(
            watched.error_text,
            code,
            &container.stderr_end,
            &secret_refs,
        )),
    }
}

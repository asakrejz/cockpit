//! Converting a draft issue of a GitHub project into an issue: several calls at GitHub that only
//! happen for an action the user clicked. The answer of GitHub (number, IDs) is booked into the
//! workspace by the same action.

use cockpit_core::api::ActionResponse;
use cockpit_core::{Action, Actor, CreatedIssue};
use cockpit_i18n::msg;

use crate::app::{AppState, now_ms};
use crate::live::Error as LiveError;
use crate::sync::ActionFailure;

impl AppState {
    pub(crate) async fn draft_convert_flow(
        &self,
        action: Action,
    ) -> Result<ActionResponse, ActionFailure> {
        let Action::ConvertDraft { item, repo, .. } = action else {
            return Err(ActionFailure::Internal);
        };
        let inner = &self.inner;
        let _lock = inner.lock.lock().await;
        let before = inner.live.copy();
        let services = self.services().await;
        let Some(client) = services.projects().map(|p| &p.client) else {
            return Err(ActionFailure::Plan(msg!(IntegrationsPlanProjectsOff)));
        };
        // Trial on a copy with a made-up answer: all the rules apply before GitHub is asked. What
        // the browser sent as `created` is never used.
        let trial = Action::ConvertDraft {
            item: item.clone(),
            repo: repo.clone(),
            created: Some(CreatedIssue {
                repo: repo.clone(),
                number: u32::MAX,
                content_id: "I_trial".into(),
                item_id: "PVTI_trial".into(),
                url: String::new(),
            }),
        };
        before
            .clone()
            .apply(trial, Actor::User, now_ms())
            .map_err(ActionFailure::Rule)?;

        let item_id = before
            .item(&item)
            .and_then(|i| i.project.as_ref())
            .map(|p| p.item_id.clone())
            .ok_or(ActionFailure::Internal)?;
        let made = client.convert_draft(&item_id, &repo).await.map_err(|e| {
            tracing::warn!("GitHub Projects: converting a draft failed: {e}");
            ActionFailure::Service(msg!(
                ServerRunServiceFailed,
                service = "GitHub".to_string(),
                error = e.msg()
            ))
        })?;
        inner
            .written
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let done = Action::ConvertDraft {
            item,
            repo,
            created: Some(made),
        };
        match self.local_apply(done, Actor::User).await {
            Ok(answer) => Ok(answer),
            Err(LiveError::Action(e)) => Err(ActionFailure::Service(msg!(
                ServerRunServiceDoneNotApplied,
                error = e.msg()
            ))),
            Err(LiveError::Save(m)) => Err(ActionFailure::Save(m)),
        }
    }
}

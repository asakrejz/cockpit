//! Handlers of the ticket drafts: start, discard and the reports of the agent.

use cockpit_i18n::msg;

use super::*;
use crate::draft::{DraftCheckout, DraftTarget};

impl Workspace {
    pub(super) fn perform_start_ticket_draft(
        &mut self,
        target: DraftTarget,
        text: String,
        checkout: DraftCheckout,
        at_ms: u64,
    ) -> Result<Vec<Note>, ActionError> {
        let repo = checkout.repo.clone();
        self.start_ticket_draft(&target, &text, checkout, at_ms)?;
        Ok(vec![Note::coded_general(msg!(
            CoreDraftLogStarted,
            repo = &repo
        ))])
    }

    pub(super) fn perform_discard_ticket_draft(
        &mut self,
        draft: String,
    ) -> Result<Vec<Note>, ActionError> {
        if !self.discard_ticket_draft(&draft) {
            return Err(ActionError::NothingToDo);
        }
        Ok(vec![Note::coded_general(msg!(CoreDraftLogRemoved))])
    }

    pub(super) fn perform_report_ticket_draft(
        &mut self,
        key: String,
        report: AgentReport,
        at_ms: u64,
    ) -> Result<Vec<Note>, ActionError> {
        let effect = self
            .report_ticket_draft(&key, report, at_ms)
            .ok_or(ActionError::NothingToDo)?;
        let note = if effect.finished {
            Some(msg!(CoreDraftLogReady))
        } else {
            effect
                .failed
                .map(|reason| msg!(CoreDraftLogFailed, reason = reason))
        };
        Ok(note
            .map(|m| Note::coded_general(m).by(Actor::Agent))
            .into_iter()
            .collect())
    }
}

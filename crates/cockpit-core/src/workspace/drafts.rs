use super::*;
use crate::draft::{DraftCheckout, DraftEffect, DraftKind, DraftTarget, MAX_PROBLEM, TicketDraft};

impl Workspace {
    // ---------- Ticket drafts ----------

    /// The draft of this kind, if there is one.
    pub fn ticket_draft(&self, kind: DraftKind) -> Option<&TicketDraft> {
        self.drafts.iter().find(|d| d.kind() == kind)
    }

    pub fn draft_by_key(&self, key: &str) -> Option<&TicketDraft> {
        self.drafts.iter().find(|d| d.key == key)
    }

    /// Starts a draft and replaces a finished one of the same kind. One draft per kind works at a
    /// time, and a working draft counts for the limit of parallel runs. `Ok` is its key.
    pub(crate) fn start_ticket_draft(
        &mut self,
        target: &DraftTarget,
        text: &str,
        checkout: DraftCheckout,
        at_ms: u64,
    ) -> Result<String, ActionError> {
        let text = text.trim();
        let target = target.cleaned().ok_or(ActionError::InvalidInput)?;
        if text.is_empty() || text.chars().count() > MAX_PROBLEM || !repo_name_valid(&checkout.repo)
        {
            return Err(ActionError::InvalidInput);
        }
        if self
            .ticket_draft(target.kind())
            .is_some_and(TicketDraft::is_running)
        {
            return Err(ActionError::Agent(AgentError::AlreadyRunning));
        }
        if let Some(max) = self.parallel_full() {
            return Err(ActionError::ParallelLimit(max));
        }
        let draft = TicketDraft::new(target, text.to_string(), checkout, at_ms);
        let key = draft.key.clone();
        self.drafts.retain(|d| d.kind() != draft.kind());
        self.drafts.push(draft);
        Ok(key)
    }

    /// Removes the draft; a working one is thereby cancelled. `false` if there is none.
    pub(crate) fn discard_ticket_draft(&mut self, key: &str) -> bool {
        let before = self.drafts.len();
        self.drafts.retain(|d| d.key != key);
        self.drafts.len() != before
    }

    /// Books a report of the agent on the draft `key`, with its consumption in the ledger.
    /// `None` if the report does not fit: then everything stays as it was.
    pub(crate) fn report_ticket_draft(
        &mut self,
        key: &str,
        report: AgentReport,
        now_ms: u64,
    ) -> Option<DraftEffect> {
        let limits = self.limits.clone();
        let month_spent = self.spent_month(now_ms).cost_cents;
        let draft = self.drafts.iter_mut().find(|d| d.key == key)?;
        let effect = draft.report(report, &limits, month_spent)?;
        if let Some(usage) = effect.usage {
            self.charge(now_ms, key, usage);
        }
        Some(effect)
    }
}

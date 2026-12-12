//! A new ticket: the flow that asks the active provider to create it and books its answer.
//! Creating happens only for an action the user clicked; the provider's answer is booked into
//! the workspace by the same action. Iteration, assignee and priority chosen with it follow as
//! actions of their own on the new ticket.

use cockpit_core::api::ActionResponse;
use cockpit_core::{Action, ActionError, Actor, Capabilities, NewTicket, TicketProvider};
use cockpit_i18n::{ArgValue, Msg, msg};
use cockpit_integrations::Services;
use cockpit_integrations::outbound::plan_call;

use crate::app::{AppState, now_ms};
use crate::live::Error as LiveError;
use crate::sync::ActionFailure;

impl AppState {
    /// Creates the ticket of an `Action::CreateTicket` at the active provider and then books it.
    /// The rules run first on a copy with a made-up answer, so nothing reaches the provider that
    /// would be refused afterwards. What the browser sent as `created` is never used.
    ///
    /// The chosen iteration, assignee and priority are set one after another once the ticket is
    /// booked. A step that fails leaves the ticket as it is, the other steps still run, and the
    /// success response carries a warning naming every step that failed.
    pub(crate) async fn ticket_create_flow(
        &self,
        action: Action,
    ) -> Result<ActionResponse, ActionFailure> {
        let Action::CreateTicket(new) = action else {
            return Err(ActionFailure::Internal);
        };
        let inner = &self.inner;
        let _lock = inner.lock.lock().await;
        let services = self.services().await;
        let wanted = new.provider.unwrap_or(self.sources().ticket_provider);
        let Some(tickets) = services.tickets.as_ref().filter(|t| t.provider() == wanted) else {
            return Err(ActionFailure::Plan(not_set_up(wanted)));
        };
        let mut new = *new;
        new.provider = Some(wanted);
        new.created = None;
        let before = inner.live.copy();
        // A provider that creates nothing answers the rules' refusal, not an internal error.
        if Capabilities::of(wanted.source()).create.is_none() {
            return Err(ActionFailure::Rule(ActionError::NotOffered));
        }
        let trial = new.with_trial_answer().ok_or(ActionFailure::Internal)?;
        before
            .clone()
            .apply(Action::CreateTicket(Box::new(trial)), Actor::User, now_ms())
            .map_err(ActionFailure::Rule)?;

        let made = tickets.create(&new, &before).await.map_err(|e| {
            tracing::warn!("{}: creating a ticket failed: {e}", tickets.service());
            ActionFailure::Service(msg!(
                ServerRunServiceFailed,
                service = tickets.service().to_string(),
                error = e.msg()
            ))
        })?;
        inner
            .written
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let (item, key) = made.ticket.item();
        let steps = follow_ups(&new, &item);
        let mut failed: Vec<_> = made.initial_status_warning.into_iter().collect();
        let done = NewTicket {
            // The chosen column is not confirmed when the provider rejected the write.
            status: if failed.is_empty() { new.status } else { None },
            created: Some(made.ticket),
            ..new
        };
        let mut answer = match self
            .local_apply(Action::CreateTicket(Box::new(done)), Actor::User)
            .await
        {
            Ok(answer) => answer,
            Err(LiveError::Action(e)) => {
                return Err(ActionFailure::Service(msg!(
                    ServerRunServiceDoneNotApplied,
                    error = e.msg()
                )));
            }
            Err(LiveError::Save(m)) => return Err(ActionFailure::Save(m)),
        };

        for step in steps {
            match self.new_ticket_step(&services, &step).await {
                Ok(Some(next)) => {
                    answer.revision = next.revision;
                    answer.logged += next.logged;
                }
                Ok(None) => {}
                Err(error) => {
                    let message = step_failed(&step, error);
                    tracing::warn!(
                        "{}: {key}: {}",
                        tickets.service(),
                        message.render(cockpit_i18n::Lang::En)
                    );
                    failed.push(message);
                }
            }
        }
        if !failed.is_empty() {
            answer.warning = Some(msg!(
                InboxNewTicketIncomplete,
                key = key,
                steps = ArgValue::joined(failed, " ")
            ));
        }
        Ok(answer)
    }

    /// One choice on the ticket the provider has just created, on the course of any action: the
    /// rules, then the provider, then the booking. The caller holds the lock. `None`: nothing was
    /// to book.
    async fn new_ticket_step(
        &self,
        services: &Services,
        action: &Action,
    ) -> Result<Option<ActionResponse>, Msg> {
        let before = self.inner.live.copy();
        let mut after = before.clone();
        // The booked ticket holds placeholders (nobody, medium priority) while the provider
        // applies its own defaults. A choice equal to a placeholder therefore still goes out.
        let books = match after.apply(action.clone(), Actor::User, now_ms()) {
            Ok(_) => true,
            Err(ActionError::Unchanged) => false,
            Err(e) => return Err(e.msg()),
        };
        let targets = services.targets(self.agent_repos().default);
        if let Some(call) = plan_call(&before, &after, action, &targets).map_err(|e| e.0)? {
            services.execute(&call).await.map_err(|e| e.msg())?;
            self.inner
                .written
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        if !books {
            return Ok(None);
        }
        match self.local_apply(action.clone(), Actor::User).await {
            Ok(answer) => Ok(Some(answer)),
            Err(LiveError::Action(e)) => Err(msg!(ServerRunServiceDoneNotApplied, error = e.msg())),
            Err(LiveError::Save(m)) => Err(Msg::raw(m)),
        }
    }
}

/// The actions that set the choices of `new` on the ticket `item`, in the order they run.
fn follow_ups(new: &NewTicket, item: &str) -> Vec<Action> {
    let item = || item.to_string();
    [
        new.iteration.clone().map(|sprint| Action::MoveToSprint {
            item: item(),
            sprint: Some(sprint),
        }),
        new.assignee.clone().map(|person| Action::AssignTicket {
            item: item(),
            person,
        }),
        new.priority.map(|priority| Action::SetPriority {
            item: item(),
            priority,
        }),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The provider has no connection.
fn not_set_up(provider: TicketProvider) -> Msg {
    match provider {
        TicketProvider::Jira => msg!(IntegrationsJiraNotSetUp),
        TicketProvider::GitHubProjects => msg!(IntegrationsPlanProjectsOff),
        TicketProvider::OpenProject => msg!(IntegrationsOpenprojectNotSetUp),
    }
}

/// Says which choice of a new ticket was not set, and why.
fn step_failed(step: &Action, error: Msg) -> Msg {
    match step {
        Action::MoveToSprint { .. } => msg!(InboxNewTicketSprintFailed, error = error),
        Action::AssignTicket { .. } => msg!(InboxNewTicketAssigneeFailed, error = error),
        _ => msg!(InboxNewTicketPriorityFailed, error = error),
    }
}

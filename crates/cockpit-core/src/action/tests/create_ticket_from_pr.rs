use super::*;
use crate::sync::{Loaded, Outcome, PrLink, Remote, SourceData};
use crate::{CreatedJiraTicket, CreatedTicket, NewTicket, PrRef, Review, Source, TicketProvider};

fn review_in(repo: &str) -> Review {
    let mut review = ws().reviews.into_iter().next().unwrap();
    review.repo = repo.into();
    review.number = 71;
    review.title = "Repair export".into();
    review.description = "Update the export dialog.".into();
    review.branch = "fix/export".into();
    review.ticket_key = None;
    review
}

fn new_from(pr: PrKey) -> NewTicket {
    NewTicket {
        provider: Some(TicketProvider::Jira),
        project: "BAU".into(),
        issue_type: Some("Task".into()),
        title: "Repair export".into(),
        from_pr: Some(pr),
        created: Some(CreatedTicket::Jira(CreatedJiraTicket {
            id: "bau-999".into(),
            key: "BAU-999".into(),
            url: String::new(),
        })),
        ..Default::default()
    }
}

fn github_sync(ws: &Workspace, reviews: Vec<Review>) -> Workspace {
    let prs = reviews
        .iter()
        .map(|r| PrLink {
            number: r.number,
            repo: r.repo.clone(),
            head_sha: String::new(),
        })
        .collect();
    let remote = Remote {
        sources: vec![SourceData {
            source: Source::GitHub,
            outcome: Outcome::Loaded(Loaded {
                prs,
                reviews,
                ..Default::default()
            }),
        }],
    };
    crate::sync::merge(ws, &remote, T).0
}

#[test]
fn the_created_ticket_links_only_to_the_selected_repo_and_survives_review_sync() {
    let app = review_in("acme/app");
    let other = review_in("acme/web");
    let mut w = github_sync(&ws(), vec![other.clone(), app.clone()]);
    let pr = app.key();
    let action = Action::CreateTicket(Box::new(new_from(pr.clone())));
    let result = ok(&mut w, action, 2);
    let read = |ws: &Workspace| ws.ticket_of_pr(&pr).map(|ticket| ticket.key.clone());
    assert_eq!(result.logged, 2);
    assert_eq!(read(&w).as_deref(), Some("BAU-999"));
    assert!(w.ticket_of_pr(other.key()).is_none());
    let item = w.item("bau-999").unwrap();
    assert_eq!(item.pr.as_ref().map(PrRef::key), Some(pr.clone()));
    assert_eq!(item.branch.as_deref(), Some("fix/export"));
    assert!(!w.review(app.key()).unwrap().lacks_ticket());

    let w = github_sync(&w, vec![other.clone(), app.clone()]);
    assert_eq!(read(&w).as_deref(), Some("BAU-999"));
    let w = github_sync(&w, vec![other.clone()]);
    assert!(w.review(app.key()).is_none(), "not returned by this sync");
    let w = github_sync(&w, vec![other.clone(), app]);
    assert_eq!(read(&w).as_deref(), Some("BAU-999"));
    assert!(w.ticket_of_pr(other.key()).is_none());
}

#[test]
fn a_linked_or_unavailable_pull_request_cannot_create_another_ticket() {
    let app = review_in("acme/app");
    let pr = app.key();
    let mut w = github_sync(&ws(), vec![app.clone()]);
    ok(
        &mut w,
        Action::CreateTicket(Box::new(new_from(pr.clone()))),
        2,
    );
    // The second request has an unused result, to test the link guard rather than duplicate IDs.
    let mut second = new_from(pr.clone());
    second.created = Some(CreatedTicket::Jira(CreatedJiraTicket {
        id: "bau-998".into(),
        key: "BAU-998".into(),
        url: String::new(),
    }));
    fails(
        &mut w,
        Action::CreateTicket(Box::new(second)),
        ActionError::PullRequestHasTicket(pr),
    );
    assert!(w.item("bau-998").is_none());

    let unknown = PrKey::new("acme/other", app.number);
    fails(
        &mut w,
        Action::CreateTicket(Box::new(new_from(unknown.clone()))),
        ActionError::UnknownReview(unknown),
    );
    let unqualified = PrKey::new("", app.number);
    fails(
        &mut w,
        Action::CreateTicket(Box::new(new_from(unqualified))),
        ActionError::InvalidInput,
    );
}

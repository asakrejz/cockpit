//! A Jira ticket for a pull request that has none: whether to offer one, and what it starts with.

use crate::link::PrTexts;
use crate::review::Review;

/// The longest summary Jira accepts, in characters.
pub const MAX_SUMMARY_CHARS: usize = 255;

/// Title and description a new ticket starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TicketText {
    pub summary: String,
    pub description: String,
}

impl Review {
    /// Is a new ticket on offer for this pull request? Not when it already belongs to one
    /// (`ticket_key`), or when its branch or title names one ([`PrTexts::ticket_keys`]). A ticket
    /// that only the description mentions counts once it is linked.
    pub fn lacks_ticket(&self) -> bool {
        let named = PrTexts {
            description: "",
            ..PrTexts::of_review(self)
        };
        self.ticket_key.is_none() && named.ticket_keys().is_empty()
    }

    /// The text of a ticket made from this pull request: its title as one line of at most
    /// [`MAX_SUMMARY_CHARS`] characters, and its description with `\n` line ends.
    pub fn ticket_text(&self) -> TicketText {
        let title = self.title.split_whitespace().collect::<Vec<_>>().join(" ");
        let summary: String = title.chars().take(MAX_SUMMARY_CHARS).collect();
        TicketText {
            summary: summary.trim_end().to_string(),
            description: self.description.replace("\r\n", "\n").trim().to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn review(branch: &str, title: &str, description: &str) -> Review {
        let mut review = crate::demo::workspace().reviews[0].clone();
        review.repo = "acme/app".into();
        review.ticket_key = None;
        review.branch = branch.into();
        review.title = title.into();
        review.description = description.into();
        review
    }

    #[test]
    fn a_pull_request_without_a_key_in_branch_or_title_lacks_a_ticket() {
        assert!(review("fix/typo", "Fix a typo", "").lacks_ticket());
        assert!(!review("feature/bau-142-focus", "Focus ring", "").lacks_ticket());
        assert!(!review("fix/focus", "BAU-142: Focus ring", "").lacks_ticket());
        assert!(!review("fix/focus", "Focus ring, fixes #12", "").lacks_ticket());
    }

    #[test]
    fn a_key_only_in_the_description_does_not_count_until_it_is_linked() {
        let mut pr = review("fix/typo", "Fix a typo", "Follow-up of BAU-142.");
        assert!(pr.lacks_ticket());
        pr.ticket_key = Some("BAU-142".into());
        assert!(!pr.lacks_ticket());
    }

    #[test]
    fn the_ticket_text_comes_from_title_and_description() {
        let text = review("b", "  Fix a\ttypo ", "\r\nFirst.\r\n\r\nSecond.\r\n").ticket_text();
        assert_eq!(text.summary, "Fix a typo");
        assert_eq!(text.description, "First.\n\nSecond.");
    }

    #[test]
    fn a_long_title_is_cut_to_what_jira_accepts() {
        let text = review("b", &"ä".repeat(300), "").ticket_text();
        assert_eq!(text.summary.chars().count(), MAX_SUMMARY_CHARS);
        assert_eq!(text.description, "");
    }
}

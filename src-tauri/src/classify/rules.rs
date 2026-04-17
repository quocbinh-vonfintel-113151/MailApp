//! Cheap, deterministic pre-classifier. Runs before any LLM call.
//!
//! Order of checks (first hit wins):
//!   1. Junk heuristics (`List-Unsubscribe` header, `Precedence: bulk`,
//!      known bulk senders).
//!   2. Sender-domain rules (`*@amazon.com` → Amazon).
//!   3. Subject regex rules (e.g. "lease", "invoice").
//!
//! Returns `None` when no rule matches; the caller should then fall back to
//! the LLM classifier.

use super::Label;
use crate::gmail::client::RawMessage;
use once_cell::sync::Lazy;
use regex::Regex;

static IMPORTANT_SUBJECT: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(lease|contract|agreement|invoice|tax|1099|w-?2|legal notice)\b")
        .expect("valid regex")
});

static AMAZON_FROM: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)@(amazon\.[a-z.]+|amzn\.com)").expect("valid regex"));

pub fn try_label(msg: &RawMessage) -> Option<Label> {
    if is_bulk(msg) {
        return Some(Label::Junk);
    }
    if AMAZON_FROM.is_match(&msg.from) {
        return Some(Label::Amazon);
    }
    if IMPORTANT_SUBJECT.is_match(&msg.subject) {
        return Some(Label::Important);
    }
    None
}

fn is_bulk(msg: &RawMessage) -> bool {
    msg.raw_headers.iter().any(|(k, v)| {
        let k = k.to_ascii_lowercase();
        if k == "list-unsubscribe" {
            return true;
        }
        if k == "precedence" && v.eq_ignore_ascii_case("bulk") {
            return true;
        }
        false
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(from: &str, subject: &str, headers: Vec<(&str, &str)>) -> RawMessage {
        RawMessage {
            id: "x".into(),
            thread_id: "x".into(),
            subject: subject.into(),
            from: from.into(),
            snippet: String::new(),
            received_at: "2026-04-17T00:00:00Z".into(),
            raw_headers: headers
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body_plain: String::new(),
            body_html: None,
        }
    }

    #[test]
    fn list_unsubscribe_is_junk() {
        let m = msg(
            "news@substack.com",
            "Weekly roundup",
            vec![("List-Unsubscribe", "<mailto:u@s.com>")],
        );
        assert_eq!(try_label(&m), Some(Label::Junk));
    }

    #[test]
    fn amazon_sender_routes_to_amazon() {
        let m = msg("ship-confirm@amazon.com", "Your order", vec![]);
        assert_eq!(try_label(&m), Some(Label::Amazon));
    }

    #[test]
    fn lease_subject_is_important() {
        let m = msg("landlord@example.com", "Your lease renewal", vec![]);
        assert_eq!(try_label(&m), Some(Label::Important));
    }

    #[test]
    fn unknown_defers_to_llm() {
        let m = msg("friend@example.com", "hey", vec![]);
        assert_eq!(try_label(&m), None);
    }
}

//! Cheap, deterministic pre-classifier. Runs before any LLM call.
//!
//! Order of checks (first hit wins):
//!   1. Bulk heuristics (`List-Unsubscribe` header, `Precedence: bulk`) → Other.
//!   2. Amazon sender domain → Other (event extractor already mines its value
//!      onto the Calendar, so the message itself is "everything else").
//!
//! Subject-keyword heuristics for Respond / Important were removed --
//! they were regex guesses that mislabeled past-tense receipts as
//! action-required. Any email that isn't mechanically identifiable as
//! bulk / Amazon falls through to the LLM, which reads subject + body +
//! sender together and routes with context.
//!
//! Returns `None` when no rule matches; the caller should then fall back to
//! the LLM classifier.

use super::Label;
use crate::gmail::client::RawMessage;
use once_cell::sync::Lazy;
use regex::Regex;

static AMAZON_FROM: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)@(amazon\.[a-z.]+|amzn\.com)").expect("valid regex"));

pub fn try_label(msg: &RawMessage) -> Option<Label> {
    if is_bulk(msg) {
        return Some(Label::Other);
    }
    if AMAZON_FROM.is_match(&msg.from) {
        return Some(Label::Other);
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
            label_ids: vec![],
        }
    }

    #[test]
    fn list_unsubscribe_is_other() {
        let m = msg(
            "news@substack.com",
            "Weekly roundup",
            vec![("List-Unsubscribe", "<mailto:u@s.com>")],
        );
        assert_eq!(try_label(&m), Some(Label::Other));
    }

    #[test]
    fn amazon_sender_is_other() {
        let m = msg("ship-confirm@amazon.com", "Your order", vec![]);
        assert_eq!(try_label(&m), Some(Label::Other));
    }

    #[test]
    fn subject_keywords_defer_to_llm() {
        // No more subject-regex guessing. Everything non-bulk,
        // non-Amazon flows to Ollama.
        let m = msg("billing@acme.com", "Invoice #4421 — payment due", vec![]);
        assert_eq!(try_label(&m), None);
        let m = msg("purchase-noreply@twitch.tv", "Invoice Receipt", vec![]);
        assert_eq!(try_label(&m), None);
        let m = msg("landlord@example.com", "Your lease renewal", vec![]);
        assert_eq!(try_label(&m), None);
    }

    #[test]
    fn unknown_defers_to_llm() {
        let m = msg("friend@example.com", "hey", vec![]);
        assert_eq!(try_label(&m), None);
    }
}

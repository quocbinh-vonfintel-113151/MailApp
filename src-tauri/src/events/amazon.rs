//! Deterministic parser for Amazon shipment/delivery emails. Cheap enough
//! to always run before the LLM extractor for any `*@amazon.*` sender.

use super::extract::ExtractedEvent;
use crate::gmail::client::RawMessage;
use once_cell::sync::Lazy;
use regex::Regex;

static ORDER_ID: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?:order[#\s]*)(\d{3}-\d{7}-\d{7})").expect("valid regex"));

static ARRIVING: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)arriv(?:ing|es|e).{0,30}?(\d{4}-\d{2}-\d{2}|[A-Z][a-z]+ \d{1,2}, \d{4})")
        .expect("valid regex")
});

pub fn try_parse(msg: &RawMessage) -> Option<ExtractedEvent> {
    if !msg.from.to_ascii_lowercase().contains("amazon") {
        return None;
    }
    let subject_lc = msg.subject.to_ascii_lowercase();
    let (kind, status) = if subject_lc.contains("delivered") {
        ("amazon_delivered", "delivered")
    } else if subject_lc.contains("shipped")
        || subject_lc.contains("ordered")
        || subject_lc.contains("arriving")
    {
        ("amazon_pending", "pending")
    } else {
        return None;
    };

    let order = ORDER_ID
        .captures(&msg.body_plain)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());
    let date = ARRIVING
        .captures(&msg.body_plain)
        .and_then(|c| c.get(1))
        .and_then(|m| normalize_date(m.as_str()))
        .unwrap_or_else(|| msg.received_at[..10].to_string());

    Some(ExtractedEvent {
        kind: kind.to_string(),
        date,
        end_date: None,
        title: order
            .map(|o| format!("Order {}", o))
            .unwrap_or_else(|| msg.subject.clone()),
        location: None,
        description: Some(msg.snippet.clone()),
        status: Some(status.into()),
    })
}

fn normalize_date(s: &str) -> Option<String> {
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return Some(d.format("%Y-%m-%d").to_string());
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%B %d, %Y") {
        return Some(d.format("%Y-%m-%d").to_string());
    }
    None
}

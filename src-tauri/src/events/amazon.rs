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

/// Amazon subject lines typically wrap the item name in straight or curly
/// quotes, e.g. `Ordered: 3 "Pocheon 300g..."` or `Shipped: "…"`. Grab the
/// first quoted chunk to use as a human-readable title.
static ITEM_IN_QUOTES: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r#"["\u{201C}]([^"\u{201D}]+)["\u{201D}]"#).expect("valid regex")
});

pub fn item_name_from_subject(subject: &str) -> Option<String> {
    ITEM_IN_QUOTES
        .captures(subject)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
}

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
        .unwrap_or_else(|| local_date_from_rfc3339(&msg.received_at));

    let item = item_name_from_subject(&msg.subject);

    // Title: prefer the item the user actually ordered, fall back to the
    // subject if we couldn't find one. Order number moves into the
    // description where it's still retrievable.
    let title = item.clone().unwrap_or_else(|| msg.subject.clone());
    let description = match (&item, &order) {
        (Some(_), Some(id)) => Some(format!("Order {id}")),
        (Some(_), None) => Some(msg.snippet.clone()),
        (None, _) => Some(msg.snippet.clone()),
    };

    Some(ExtractedEvent {
        kind: kind.to_string(),
        date,
        end_date: None,
        title,
        location: None,
        description,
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

/// `msg.received_at` is an RFC3339 string in UTC (internalDate is UTC). If
/// we just slice [..10] we get the UTC date, which rolls forward for users
/// in western timezones reading evening mail. Parse + convert to the
/// machine's local timezone before extracting the calendar date.
fn local_date_from_rfc3339(s: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| s.chars().take(10).collect())
}

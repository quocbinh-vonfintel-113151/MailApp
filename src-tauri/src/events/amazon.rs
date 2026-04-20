//! Deterministic parser for Amazon shipment/delivery emails. Cheap enough
//! to always run before the LLM extractor for any `*@amazon.*` sender.

use super::extract::ExtractedEvent;
use crate::gmail::client::RawMessage;
use chrono::{Datelike, NaiveDate, Weekday};
use once_cell::sync::Lazy;
use regex::Regex;

static ORDER_ID: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(?:order[#\s]*)(\d{3}-\d{7}-\d{7})").expect("valid regex"));

/// Captures "arriving / arrives / arrive" plus the following up-to-80
/// chars as a full phrase. `normalize_arrival_date` scans the phrase for
/// any of: ISO date, "Month DD, YYYY", "Month DD" (no year), weekday
/// name, or "today"/"tomorrow" -- Amazon's shipment-email wording varies
/// by locale and by product and the old "requires a full year" regex
/// missed the very common "Arriving Wednesday" / "Arriving Wed, Apr 23"
/// formats, so no hollow arriving dot was produced.
static ARRIVING: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)arriv(?:ing|es|e)[^\n\r]{0,80}").expect("valid regex")
});

static ISO_DATE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(\d{4}-\d{2}-\d{2})").expect("valid regex"));
static MONTH_DAY_YEAR: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)\b(Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|Jul(?:y)?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)\s+(\d{1,2})(?:st|nd|rd|th)?,?\s+(\d{4})",
    )
    .expect("valid regex")
});
static MONTH_DAY: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)\b(Jan(?:uary)?|Feb(?:ruary)?|Mar(?:ch)?|Apr(?:il)?|May|Jun(?:e)?|Jul(?:y)?|Aug(?:ust)?|Sep(?:t(?:ember)?)?|Oct(?:ober)?|Nov(?:ember)?|Dec(?:ember)?)\s+(\d{1,2})(?:st|nd|rd|th)?\b",
    )
    .expect("valid regex")
});
static WEEKDAY_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(Mon(?:day)?|Tue(?:s(?:day)?)?|Wed(?:nesday)?|Thu(?:r(?:s(?:day)?)?)?|Fri(?:day)?|Sat(?:urday)?|Sun(?:day)?)\b")
        .expect("valid regex")
});
static TODAY_TOMORROW: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)\b(today|tomorrow)\b").expect("valid regex"));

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

pub fn try_parse(msg: &RawMessage) -> Vec<ExtractedEvent> {
    if !msg.from.to_ascii_lowercase().contains("amazon") {
        return vec![];
    }
    let subject_lc = msg.subject.to_ascii_lowercase();

    // Order-confirmation variants. Amazon ships multiple subject templates
    // depending on locale, device and promotion -- most do NOT contain the
    // literal past-tense word "ordered". Matching the single token missed
    // e.g. "Your Amazon.com order of 'OPTASE Dry Eye...'" so no pending
    // event was ever minted and the delivered email later landed as a
    // standalone row on the delivery day instead of the order day.
    let is_ordered = subject_lc.contains("ordered")
        || subject_lc.contains("order confirmation")
        || subject_lc.contains("order placed")
        || subject_lc.contains("amazon.com order")
        || subject_lc.contains("amazon order")
        || subject_lc.starts_with("order:")
        || subject_lc.starts_with("your order");

    // Shipment-notification subjects start with a shipment keyword.
    // Using a prefix/strong check instead of any-substring avoids
    // mis-classifying order confirmations like
    //   "Your Amazon.com order of 'X' arriving tomorrow"
    // where "arriving" is really about the freshly-minted order's ETA,
    // not a ship-day advance notice. True ship mails always lead with
    // "Shipped:", "Arriving:", "Arriving today", "Out for delivery", or
    // the order-neutral "Your package has shipped" / "is on its way".
    let is_shipped = subject_lc.starts_with("shipped")
        || subject_lc.starts_with("arriving:")
        || subject_lc.starts_with("arriving today")
        || subject_lc.starts_with("arriving tomorrow")
        || subject_lc.starts_with("out for delivery")
        || subject_lc.contains("has shipped")
        || subject_lc.contains("package has shipped")
        || subject_lc.contains("order shipped")
        || subject_lc.contains("order has shipped")
        || subject_lc.contains("ships tomorrow")
        || subject_lc.contains("shipped today");

    // Delivered variants. Same broadening -- "has been delivered" /
    // "delivery confirmed" both occur in practice.
    let is_delivered = subject_lc.contains("delivered")
        || subject_lc.contains("delivery confirmed");

    if !is_delivered && !is_ordered && !is_shipped {
        return vec![];
    }

    // Priority: shipment > order-confirmation. A subject like "Your order
    // shipped" matches both broad checks, but semantically it's a shipment
    // notification, not a fresh order. Suppress the order flag so we don't
    // mint a redundant pending dot on the ship day.
    let is_ordered = is_ordered && !is_shipped;

    let html_empty = String::new();
    let body_html = msg.body_html.as_ref().unwrap_or(&html_empty);
    let order = ORDER_ID
        .captures(&msg.body_plain)
        .or_else(|| ORDER_ID.captures(body_html))
        .or_else(|| ORDER_ID.captures(&msg.snippet))
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string());
    let mail_date_naive = local_naive_date_from_rfc3339(&msg.received_at)
        .unwrap_or_else(|| chrono::Local::now().date_naive());
    let mail_date = mail_date_naive.format("%Y-%m-%d").to_string();
    // Look for the "arriving <date>" phrase in body_plain, then HTML body
    // (Amazon order confirmations are often HTML-only and body_plain
    // comes back empty or minimal), then snippet, then subject. Subject
    // wins as a last resort because order confirmations sometimes
    // advertise the ETA right there ("Your order of 'X' arriving
    // tomorrow").
    let arriving_date = ARRIVING
        .find(&msg.body_plain)
        .or_else(|| ARRIVING.find(body_html))
        .or_else(|| ARRIVING.find(&msg.snippet))
        .or_else(|| ARRIVING.find(&msg.subject))
        .and_then(|m| normalize_arrival_date(m.as_str(), mail_date_naive));
    // Diagnostic: when an order/shipment Amazon email produces no
    // arriving_date, log what we scanned so we can tell whether the
    // body actually has an "arriving" phrase, and if so, why the
    // regex/normalizer rejected it. Tripped at info so it's visible
    // in the default log level.
    if arriving_date.is_none() && (is_ordered || is_shipped) {
        let body_snip: String = msg.body_plain.chars().take(400).collect();
        let html_snip: String = body_html.chars().take(400).collect();
        tracing::info!(
            subject = %msg.subject,
            body_plain_head = %body_snip,
            body_html_head = %html_snip,
            snippet_head = %msg.snippet.chars().take(300).collect::<String>(),
            "amazon: no arriving date found"
        );
    }
    let item = item_name_from_subject(&msg.subject);
    let title = item.clone().unwrap_or_else(|| msg.subject.clone());
    let base_description = match (&item, &order) {
        (Some(_), Some(id)) => format!("Order {id}"),
        _ => msg.snippet.clone(),
    };

    if is_delivered {
        // Delivered: a single event on the mail date. Arrival date is
        // irrelevant since it's already here.
        return vec![ExtractedEvent {
            kind: "amazon_delivered".to_string(),
            date: arriving_date.unwrap_or_else(|| mail_date.clone()),
            end_date: None,
            title,
            location: None,
            description: Some(base_description),
            status: Some("delivered".into()),
        }];
    }

    let mut out = Vec::new();
    // Only the initial "Ordered:" confirmation mints a pending dot, on
    // the order day. Every subsequent shipment/arriving notice just
    // contributes an arriving event on the estimated arrival day.
    if is_ordered {
        let pending_description = match &arriving_date {
            Some(d) => format!("{base_description}\nEstimated arrival: {d}"),
            None => base_description.clone(),
        };
        out.push(ExtractedEvent {
            kind: "amazon_pending".to_string(),
            date: mail_date.clone(),
            end_date: None,
            title: title.clone(),
            location: None,
            description: Some(pending_description),
            status: Some("pending".into()),
        });
    }
    if let Some(arr) = arriving_date {
        if arr != mail_date || is_shipped {
            out.push(ExtractedEvent {
                kind: "amazon_arriving".to_string(),
                date: arr,
                end_date: None,
                title,
                location: None,
                description: Some(base_description),
                status: Some("arriving".into()),
            });
        }
    }
    out
}

/// Resolve an Amazon "arriving" phrase to a concrete YYYY-MM-DD relative
/// to the email's received date. Handles:
///   1. ISO                     ("2026-04-23")
///   2. Full date with year     ("April 23, 2026")
///   3. Month + day (no year)   ("April 23")    -> same year as ref; roll fwd if past
///   4. Weekday only            ("Wednesday")   -> next occurrence strictly after ref
///   5. today / tomorrow        -> ref / ref+1
fn normalize_arrival_date(phrase: &str, reference: NaiveDate) -> Option<String> {
    if let Some(c) = ISO_DATE.captures(phrase) {
        if let Ok(d) = NaiveDate::parse_from_str(&c[1], "%Y-%m-%d") {
            return Some(d.format("%Y-%m-%d").to_string());
        }
    }
    if let Some(c) = MONTH_DAY_YEAR.captures(phrase) {
        let month = parse_month(&c[1])?;
        let day: u32 = c[2].parse().ok()?;
        let year: i32 = c[3].parse().ok()?;
        if let Some(d) = NaiveDate::from_ymd_opt(year, month, day) {
            return Some(d.format("%Y-%m-%d").to_string());
        }
    }
    if let Some(c) = MONTH_DAY.captures(phrase) {
        let month = parse_month(&c[1])?;
        let day: u32 = c[2].parse().ok()?;
        let year = reference.year();
        let candidate = NaiveDate::from_ymd_opt(year, month, day)?;
        let resolved = if candidate < reference {
            NaiveDate::from_ymd_opt(year + 1, month, day)?
        } else {
            candidate
        };
        return Some(resolved.format("%Y-%m-%d").to_string());
    }
    if let Some(c) = WEEKDAY_RE.captures(phrase) {
        let target = parse_weekday(&c[1])?;
        // "Arrives Wednesday" in an email received Wed means the NEXT
        // Wednesday, not the same day -- Amazon's shipment mails are
        // sent before arrival, never on the arrival day itself.
        let current = reference.weekday().num_days_from_monday() as i32;
        let want = target.num_days_from_monday() as i32;
        let diff = (want - current).rem_euclid(7);
        let days_ahead = if diff == 0 { 7 } else { diff };
        let resolved = reference + chrono::Duration::days(days_ahead as i64);
        return Some(resolved.format("%Y-%m-%d").to_string());
    }
    if let Some(c) = TODAY_TOMORROW.captures(phrase) {
        let word = c[1].to_ascii_lowercase();
        let resolved = if word == "today" {
            reference
        } else {
            reference + chrono::Duration::days(1)
        };
        return Some(resolved.format("%Y-%m-%d").to_string());
    }
    None
}

fn parse_month(s: &str) -> Option<u32> {
    match &s.to_ascii_lowercase()[..s.len().min(3)] {
        "jan" => Some(1),
        "feb" => Some(2),
        "mar" => Some(3),
        "apr" => Some(4),
        "may" => Some(5),
        "jun" => Some(6),
        "jul" => Some(7),
        "aug" => Some(8),
        "sep" => Some(9),
        "oct" => Some(10),
        "nov" => Some(11),
        "dec" => Some(12),
        _ => None,
    }
}

fn parse_weekday(s: &str) -> Option<Weekday> {
    match &s.to_ascii_lowercase()[..s.len().min(3)] {
        "mon" => Some(Weekday::Mon),
        "tue" => Some(Weekday::Tue),
        "wed" => Some(Weekday::Wed),
        "thu" => Some(Weekday::Thu),
        "fri" => Some(Weekday::Fri),
        "sat" => Some(Weekday::Sat),
        "sun" => Some(Weekday::Sun),
        _ => None,
    }
}

/// `msg.received_at` is an RFC3339 string in UTC (internalDate is UTC).
/// Returns the calendar date in the local timezone so western-TZ users
/// reading evening mail don't see the date roll forward a day.
fn local_naive_date_from_rfc3339(s: &str) -> Option<NaiveDate> {
    chrono::DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.with_timezone(&chrono::Local).date_naive())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gmail::client::RawMessage;

    fn msg(subject: &str, from: &str, body_plain: &str, received_at: &str) -> RawMessage {
        RawMessage {
            id: "x".into(),
            thread_id: "t".into(),
            subject: subject.into(),
            from: from.into(),
            snippet: String::new(),
            received_at: received_at.into(),
            raw_headers: vec![],
            body_plain: body_plain.into(),
            body_html: None,
            label_ids: vec![],
        }
    }

    // --- normalize_arrival_date -------------------------------------------

    fn ref_date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn arrival_iso_date() {
        let got = normalize_arrival_date("arriving 2026-05-03", ref_date("2026-04-20"));
        assert_eq!(got, Some("2026-05-03".into()));
    }

    #[test]
    fn arrival_month_day_year() {
        let got = normalize_arrival_date("arriving April 23, 2026", ref_date("2026-04-19"));
        assert_eq!(got, Some("2026-04-23".into()));
    }

    #[test]
    fn arrival_month_day_year_with_ordinal() {
        let got = normalize_arrival_date("arrives Apr 23rd, 2026", ref_date("2026-04-19"));
        assert_eq!(got, Some("2026-04-23".into()));
    }

    #[test]
    fn arrival_month_day_no_year_future_same_year() {
        // Ref date is April 19 2026; "April 23" should resolve to 2026-04-23.
        let got = normalize_arrival_date("arriving Apr 23", ref_date("2026-04-19"));
        assert_eq!(got, Some("2026-04-23".into()));
    }

    #[test]
    fn arrival_month_day_no_year_rolls_forward() {
        // Ref date is December; "January 5" should resolve to next year.
        let got = normalize_arrival_date("arrives January 5", ref_date("2026-12-20"));
        assert_eq!(got, Some("2027-01-05".into()));
    }

    #[test]
    fn arrival_weekday_next_occurrence() {
        // 2026-04-19 is Sunday; next Wednesday is 2026-04-22.
        let got = normalize_arrival_date("arrives Wednesday", ref_date("2026-04-19"));
        assert_eq!(got, Some("2026-04-22".into()));
    }

    #[test]
    fn arrival_weekday_same_day_means_next_week() {
        // 2026-04-19 is Sunday; "arrives Sunday" means NEXT Sunday.
        let got = normalize_arrival_date("arrives Sunday", ref_date("2026-04-19"));
        assert_eq!(got, Some("2026-04-26".into()));
    }

    #[test]
    fn arrival_weekday_abbreviation() {
        // 2026-04-19 Sun; Thu abbreviation should land on 2026-04-23.
        let got = normalize_arrival_date("arriving Thu, Apr 23", ref_date("2026-04-19"));
        // Prefers Month+Day over weekday when both are present.
        assert_eq!(got, Some("2026-04-23".into()));
    }

    #[test]
    fn arrival_today() {
        let got = normalize_arrival_date("arriving today", ref_date("2026-04-19"));
        assert_eq!(got, Some("2026-04-19".into()));
    }

    #[test]
    fn arrival_tomorrow() {
        let got = normalize_arrival_date("arriving tomorrow", ref_date("2026-04-19"));
        assert_eq!(got, Some("2026-04-20".into()));
    }

    #[test]
    fn arrival_no_date_returns_none() {
        let got = normalize_arrival_date("arriving soon", ref_date("2026-04-19"));
        assert_eq!(got, None);
    }

    // --- item_name_from_subject -------------------------------------------

    #[test]
    fn item_from_quoted_subject() {
        assert_eq!(
            item_name_from_subject(r#"Ordered: "Pocheon 300g Korean Ginseng""#),
            Some("Pocheon 300g Korean Ginseng".into()),
        );
    }

    #[test]
    fn item_from_qty_quoted_subject() {
        assert_eq!(
            item_name_from_subject(r#"Ordered: 3 "Pocheon 300g Korean Ginseng""#),
            Some("Pocheon 300g Korean Ginseng".into()),
        );
    }

    #[test]
    fn item_from_curly_quoted_subject() {
        assert_eq!(
            item_name_from_subject("Shipped: \u{201C}Cremo Original Shave Cream\u{201D}"),
            Some("Cremo Original Shave Cream".into()),
        );
    }

    #[test]
    fn item_missing_quotes_returns_none() {
        assert_eq!(
            item_name_from_subject("Your Amazon order has shipped"),
            None,
        );
    }

    // --- try_parse gating -------------------------------------------------

    #[test]
    fn non_amazon_sender_returns_empty() {
        let m = msg(
            "Ordered: \"X\"",
            "recruiter@alteryx.com",
            "Order 114-1234567-1234567. Arriving tomorrow.",
            "2026-04-19T12:00:00-07:00",
        );
        assert!(try_parse(&m).is_empty());
    }

    #[test]
    fn amazon_sender_with_unrelated_subject_returns_empty() {
        let m = msg(
            "Recommended for you",
            "offers@amazon.com",
            "Here are some products.",
            "2026-04-19T12:00:00-07:00",
        );
        assert!(try_parse(&m).is_empty());
    }

    // --- ordered-confirmation path ---------------------------------------

    #[test]
    fn ordered_with_tomorrow_mints_pending_and_arriving() {
        let m = msg(
            r#"Ordered: "Cremo Original Shave Cream""#,
            "auto-confirm@amazon.com",
            "Order 114-6025081-3242642\nArriving tomorrow.",
            "2026-04-19T16:57:30+00:00", // UTC; noon PT-ish
        );
        let events = try_parse(&m);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, "amazon_pending");
        assert_eq!(events[1].kind, "amazon_arriving");
        // arriving is the day after pending's date
        assert_ne!(events[0].date, events[1].date);
        assert!(events[0]
            .description
            .as_deref()
            .unwrap_or("")
            .contains("Order 114-6025081-3242642"));
        assert!(events[1]
            .description
            .as_deref()
            .unwrap_or("")
            .contains("Order 114-6025081-3242642"));
    }

    #[test]
    fn ordered_without_arriving_only_mints_pending() {
        let m = msg(
            r#"Ordered: "X""#,
            "auto-confirm@amazon.com",
            "Order 114-1111111-1111111. Thanks for your order.",
            "2026-04-19T12:00:00-07:00",
        );
        let events = try_parse(&m);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "amazon_pending");
    }

    #[test]
    fn your_amazon_com_order_variant_mints_pending() {
        // Matches new broadened is_ordered: "amazon.com order" substring.
        let m = msg(
            r#"Your Amazon.com order of "OPTASE Dry Eye""#,
            "auto-confirm@amazon.com",
            "Order 114-5596281-2141021",
            "2026-04-13T15:00:00-07:00",
        );
        let events = try_parse(&m);
        assert!(events.iter().any(|e| e.kind == "amazon_pending"));
    }

    // --- shipped / arriving path ------------------------------------------

    #[test]
    fn shipped_subject_only_mints_arriving_not_pending() {
        let m = msg(
            r#"Shipped: "X""#,
            "shipment-tracking@amazon.com",
            "Order 114-2222222-2222222. Arriving Wednesday.",
            "2026-04-19T12:00:00-07:00", // Sun -> Wed = 3 days later
        );
        let events = try_parse(&m);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "amazon_arriving");
    }

    #[test]
    fn arriving_tomorrow_subject_mints_arriving() {
        let m = msg(
            r#"Arriving tomorrow: "X""#,
            "shipment-tracking@amazon.com",
            "Order 114-3333333-3333333",
            "2026-04-19T12:00:00-07:00",
        );
        let events = try_parse(&m);
        // Subject itself carries the ETA; parser picks it up.
        assert!(events.iter().any(|e| e.kind == "amazon_arriving"));
    }

    #[test]
    fn out_for_delivery_mints_arriving() {
        let m = msg(
            r#"Out for delivery: "X""#,
            "shipment-tracking@amazon.com",
            "Order 114-4444444-4444444. Arriving today.",
            "2026-04-19T12:00:00-07:00",
        );
        let events = try_parse(&m);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "amazon_arriving");
    }

    #[test]
    fn order_shipped_variant_does_not_mint_pending() {
        // "Your order shipped" matches BOTH is_ordered (starts_with "your order")
        // AND is_shipped (contains "order shipped"). Priority rule flips it
        // to shipped-only -> no redundant pending on ship day.
        let m = msg(
            "Your order shipped",
            "shipment-tracking@amazon.com",
            "Order 114-5555555-5555555. Arriving tomorrow.",
            "2026-04-19T12:00:00-07:00",
        );
        let events = try_parse(&m);
        assert!(events.iter().all(|e| e.kind != "amazon_pending"));
        assert!(events.iter().any(|e| e.kind == "amazon_arriving"));
    }

    // --- delivered path ---------------------------------------------------

    #[test]
    fn delivered_subject_mints_delivered() {
        let m = msg(
            r#"Delivered: "X""#,
            "shipment-tracking@amazon.com",
            "Order 114-6666666-6666666. It's here!",
            "2026-04-19T12:00:00-07:00",
        );
        let events = try_parse(&m);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "amazon_delivered");
    }

    // --- body_html fallback ----------------------------------------------

    #[test]
    fn arriving_only_in_body_html_is_found() {
        let mut m = msg(
            r#"Ordered: "X""#,
            "auto-confirm@amazon.com",
            "", // empty body_plain
            "2026-04-19T12:00:00-07:00",
        );
        m.body_html = Some("<p>Order 114-7777777-7777777</p><p>Arriving tomorrow</p>".into());
        let events = try_parse(&m);
        // Expect pending + arriving despite the plain body being empty.
        assert_eq!(events.len(), 2);
        assert!(events.iter().any(|e| e.kind == "amazon_arriving"));
    }

    // --- order id regex ---------------------------------------------------

    #[test]
    fn order_id_extracted_from_body() {
        let m = msg(
            r#"Ordered: "X""#,
            "auto-confirm@amazon.com",
            "Some text\nOrder 114-1234567-1234567\nMore text",
            "2026-04-19T12:00:00-07:00",
        );
        let events = try_parse(&m);
        assert!(events
            .iter()
            .any(|e| e.description.as_deref().unwrap_or("").contains("114-1234567-1234567")));
    }

    #[test]
    fn order_id_extracted_ignoring_whitespace() {
        // "order\n#\n114-..." should still match the regex's [#\s]* bridge.
        let m = msg(
            r#"Ordered: "X""#,
            "auto-confirm@amazon.com",
            "order\n#\n114-8888888-8888888",
            "2026-04-19T12:00:00-07:00",
        );
        let events = try_parse(&m);
        assert!(events
            .iter()
            .any(|e| e.description.as_deref().unwrap_or("").contains("114-8888888-8888888")));
    }
}

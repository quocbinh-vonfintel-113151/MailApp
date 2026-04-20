//! LLM-based event extraction. For each candidate message, ask the local
//! model to return a list of events as strict JSON. Deterministic parsers
//! (see [`super::amazon`]) run first and short-circuit this path for
//! well-known senders.

use super::{Event, EventKind};
use crate::gmail::client::RawMessage;
use serde::Deserialize;

pub trait EventExtractor: Send + Sync {
    fn extract(
        &self,
        msg: &RawMessage,
    ) -> impl std::future::Future<Output = anyhow::Result<Vec<ExtractedEvent>>> + Send;
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExtractedEvent {
    pub kind: String,
    pub date: String,
    pub end_date: Option<String>,
    pub title: String,
    pub location: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
}

impl ExtractedEvent {
    pub fn into_event(self, account_id: i64, source_msg_id: String) -> Event {
        Event {
            id: 0,
            account_id,
            source_msg_id,
            kind: EventKind::from_str(&self.kind),
            date: self.date,
            end_date: self.end_date,
            title: self.title,
            location: self.location,
            description: self.description,
            status: self.status,
        }
    }
}

/// Try deterministic parsers before burning an LLM call.
pub async fn extract_events<E: EventExtractor>(
    msg: &RawMessage,
    llm: &E,
) -> anyhow::Result<Vec<ExtractedEvent>> {
    let amazon = super::amazon::try_parse(msg);
    if !amazon.is_empty() {
        return Ok(amazon);
    }
    if !looks_date_bearing(msg) {
        return Ok(vec![]);
    }
    llm.extract(msg).await
}

fn looks_date_bearing(msg: &RawMessage) -> bool {
    let from_lc = msg.from.to_ascii_lowercase();
    let subject_lc = msg.subject.to_ascii_lowercase();

    // Sender-address hints: ticketing platforms, airlines, hotels,
    // calendar/booking services. Substring match on the From address so
    // "sexynerds@buytickets.at" catches on "tickets", and hotel chains /
    // small venues can forward through generic "noreply@" without losing
    // the signal because the subject below still covers them.
    const FROM_HINTS: &[&str] = &[
        "ticket",         // ticketmaster, ticketweb, ticketfly, buytickets, etc.
        "stubhub",
        "eventbrite",
        "dice.fm",
        "seetickets",
        "axs.com",
        "songkick",
        "bandsintown",
        "livenation",
        "eventim",
        "airbnb",
        "booking.com",
        "hotels.com",
        "expedia",
        "hilton",
        "marriott",
        "hyatt",
        "ihg.com",
        "united.com",
        "delta.com",
        "americanairlines",
        "southwest.com",
        "jetblue",
        "alaskaair",
        "amtrak",
        "opentable",
        "resy.com",
        "calendly",
        "calendar",
        "invite",
        "doctor",
        "clinic",
        "dental",
        "hospital",
    ];

    // Subject hints: words that strongly imply a date-bearing payload
    // even when the sender address is opaque.
    const SUBJECT_HINTS: &[&str] = &[
        "ticket",
        "tickets",
        "order complete",
        "order confirmation",
        "booking",
        "reservation",
        "reserved",
        "itinerary",
        "flight",
        "check-in",
        "check in",
        "boarding pass",
        "appointment",
        "rescheduled",
        "confirmation #",
        "confirmation number",
        "concert",
        "event reminder",
        "your show",
        "your seat",
    ];

    FROM_HINTS.iter().any(|h| from_lc.contains(h))
        || SUBJECT_HINTS.iter().any(|h| subject_lc.contains(h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gmail::client::RawMessage;

    fn msg(subject: &str, from: &str) -> RawMessage {
        RawMessage {
            id: "x".into(),
            thread_id: "t".into(),
            subject: subject.into(),
            from: from.into(),
            snippet: String::new(),
            received_at: "2026-04-19T12:00:00-07:00".into(),
            raw_headers: vec![],
            body_plain: String::new(),
            body_html: None,
            label_ids: vec![],
        }
    }

    #[test]
    fn ticket_domains_match() {
        // sexynerds@buytickets.at regression: substring 'ticket' in "buytickets".
        assert!(looks_date_bearing(&msg(
            "Order complete: 'X'",
            "sexynerds@buytickets.at"
        )));
        assert!(looks_date_bearing(&msg(
            "Your tickets for 'Y'",
            "service@ticketmaster.com"
        )));
        assert!(looks_date_bearing(&msg(
            "A new show",
            "notifications@dice.fm"
        )));
    }

    #[test]
    fn airline_and_hotel_senders_match() {
        assert!(looks_date_bearing(&msg(
            "Your itinerary",
            "reservations@united.com"
        )));
        assert!(looks_date_bearing(&msg(
            "Welcome to Marriott",
            "rewards@marriott.com"
        )));
        assert!(looks_date_bearing(&msg(
            "Your booking",
            "noreply@airbnb.com"
        )));
    }

    #[test]
    fn subject_keyword_without_domain_match() {
        assert!(looks_date_bearing(&msg(
            "Appointment confirmation",
            "front-desk@example.com"
        )));
        assert!(looks_date_bearing(&msg(
            "Order complete #123",
            "noreply@some-store.com"
        )));
        assert!(looks_date_bearing(&msg(
            "Your seat on flight DL123",
            "ops@somewhere.com"
        )));
    }

    #[test]
    fn generic_newsletter_does_not_match() {
        assert!(!looks_date_bearing(&msg(
            "Weekly roundup",
            "news@substack.com"
        )));
        assert!(!looks_date_bearing(&msg(
            "Hello friend",
            "mom@gmail.com"
        )));
    }
}

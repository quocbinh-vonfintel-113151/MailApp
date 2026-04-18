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
    const HINTS: &[&str] = &[
        "ticketmaster",
        "stubhub",
        "eventbrite",
        "airbnb",
        "united.com",
        "delta.com",
        "americanairlines",
        "doctor",
        "calendar",
        "invite",
    ];
    HINTS.iter().any(|h| from_lc.contains(h))
        || msg.subject.to_ascii_lowercase().contains("appointment")
}

//! Ollama-backed event extractor. Only invoked after
//! [`super::extract::looks_date_bearing`] gates out non-event mail and after
//! [`super::amazon::try_parse`] short-circuits Amazon shipments. Asks the
//! local model to return a strict JSON `{ "events": [...] }` payload and
//! drops any events whose `date` isn't a valid `YYYY-MM-DD`.

use super::extract::{EventExtractor, ExtractedEvent};
use crate::gmail::client::RawMessage;
use serde::Deserialize;

const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:11434";
const DEFAULT_MODEL: &str = "llama3.1:8b-instruct-q4_K_M";

pub struct OllamaEventExtractor {
    endpoint: String,
    model: String,
    http: reqwest::Client,
}

impl Default for OllamaEventExtractor {
    fn default() -> Self {
        Self {
            endpoint: DEFAULT_ENDPOINT.into(),
            model: DEFAULT_MODEL.into(),
            http: reqwest::Client::new(),
        }
    }
}

#[derive(Deserialize)]
struct LlmPayload {
    #[serde(default)]
    events: Vec<ExtractedEvent>,
}

impl EventExtractor for OllamaEventExtractor {
    async fn extract(&self, msg: &RawMessage) -> anyhow::Result<Vec<ExtractedEvent>> {
        let prompt = build_prompt(msg);
        let url = format!("{}/api/generate", self.endpoint);
        let body = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
            "format": "json",
        });
        let resp: serde_json::Value =
            self.http.post(&url).json(&body).send().await?.json().await?;
        let raw = resp["response"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("ollama returned no response field"))?;
        let parsed: LlmPayload = serde_json::from_str(raw)?;
        Ok(parsed.events.into_iter().filter(is_valid).collect())
    }
}

fn is_valid(ev: &ExtractedEvent) -> bool {
    chrono::NaiveDate::parse_from_str(&ev.date, "%Y-%m-%d").is_ok()
}

fn build_prompt(msg: &RawMessage) -> String {
    format!(
        "Extract every date-bound event from this email. A date-bound event \
         is something the user would want to see on a calendar: a ticket \
         (concert/show/game), a flight, a hotel stay, a medical or other \
         appointment, or a bill with a due date. Ignore promotional dates \
         and generic \"save the date\" marketing.\n\
         \n\
         Respond as strict JSON with a single top-level key `events` whose \
         value is an array (possibly empty). Each event has these keys:\n\
         - kind: one of \"ticket\", \"appointment\", \"bill_due\", \"other\"\n\
         - date: the primary date in YYYY-MM-DD (required; omit the event if \
           you can't determine this)\n\
         - end_date: YYYY-MM-DD or null (for multi-day events like hotel stays)\n\
         - title: short descriptive title\n\
         - location: string or null\n\
         - description: string or null. If the email mentions a specific \
           start time (doors open / showtime / appointment time / flight \
           departure), put it on its own line in the description in the \
           format `Time: H:MM AM/PM TZ` (e.g. `Time: 7:30 PM PDT`, \
           `Time: 9:00 AM` if timezone is not stated). The rest of the \
           description is a 1-2 sentence summary.\n\
         - status: string or null (e.g. \"confirmed\", \"pending\")\n\
         \n\
         If there are no calendar-worthy events, return {{\"events\": []}}.\n\
         \n\
         From: {from}\n\
         Subject: {subject}\n\
         \n\
         Body:\n{body}",
        from = msg.from,
        subject = msg.subject,
        body = truncate(&msg.body_plain, 4000),
    )
}

fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        s
    } else {
        &s[..max]
    }
}

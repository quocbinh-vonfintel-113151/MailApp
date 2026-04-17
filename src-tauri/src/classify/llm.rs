//! Ollama-backed classifier + summariser. Runs against a local Ollama
//! instance at `http://127.0.0.1:11434`. The prompt asks the model to return
//! strict JSON conforming to [`super::Classification`].

use super::{Classification, Label, Summarizer};
use crate::gmail::client::RawMessage;
use serde::Deserialize;

const DEFAULT_ENDPOINT: &str = "http://127.0.0.1:11434";
const DEFAULT_MODEL: &str = "llama3.1:8b-instruct-q4_K_M";

pub struct OllamaSummarizer {
    endpoint: String,
    model: String,
    http: reqwest::Client,
}

impl Default for OllamaSummarizer {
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
    label: String,
    tldr: Option<String>,
    importance: u8,
}

impl Summarizer for OllamaSummarizer {
    async fn classify(&self, msg: &RawMessage) -> anyhow::Result<Classification> {
        let prompt = build_prompt(msg);
        let url = format!("{}/api/generate", self.endpoint);
        let body = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
            "format": "json",
        });
        let resp: serde_json::Value = self.http.post(&url).json(&body).send().await?.json().await?;
        let raw = resp["response"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("ollama returned no response field"))?;
        let parsed: LlmPayload = serde_json::from_str(raw)?;
        Ok(Classification {
            label: parse_label(&parsed.label),
            tldr: parsed.tldr,
            importance: parsed.importance.min(100),
        })
    }
}

fn parse_label(s: &str) -> Label {
    match s.to_ascii_lowercase().as_str() {
        "respond" => Label::Respond,
        "important" => Label::Important,
        "archive" => Label::Archive,
        _ => Label::Other,
    }
}

fn build_prompt(msg: &RawMessage) -> String {
    format!(
        "Classify this email into exactly one of four labels:\n\
         - respond: the recipient needs to reply or take action (unpaid \
           invoices, questions expecting an answer, recruiter outreach, \
           scheduling requests).\n\
         - important: important but informational — no reply needed \
           (security alerts, policy updates, lease notices, legal notices).\n\
         - archive: past-tense transaction records (paid invoices, order \
           confirmations, shipping notifications already delivered, \
           receipts for completed purchases).\n\
         - other: newsletters, promotions, bulk mail, casual updates.\n\
         \n\
         Respond as strict JSON with keys `label` (one of: respond, \
         important, archive, other), `tldr` (1-2 sentences), and \
         `importance` (0-100 integer).\n\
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

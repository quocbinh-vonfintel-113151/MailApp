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

impl OllamaSummarizer {
    /// Generate a 1–3 sentence plain-prose summary for messages that the
    /// rules classifier labeled without an LLM call. Returns None when the
    /// model produces an empty string (rather than forcing the caller to
    /// treat whitespace as a real TL;DR).
    pub async fn summarize(&self, msg: &RawMessage) -> anyhow::Result<Option<String>> {
        let prompt = format!(
            "Summarize this email as one casual sentence, like you're \
             telling a friend what just came in. ONE short sentence. Skip \
             corporate language. No preamble. No \"the email says\" / \
             \"this message\". No quotes. Do not repeat the subject verbatim. \
             Just the gist.\n\
             \n\
             Good examples (match this tone):\n\
             - Your tampons arrived.\n\
             - Alteryx wants to schedule an interview.\n\
             - Your $42 Spotify bill is due Friday.\n\
             - Your Amazon order shipped, arrives Tuesday.\n\
             - Mom wants to know what time dinner is.\n\
             - Chase security alert: new device signed in.\n\
             \n\
             From: {from}\n\
             Subject: {subject}\n\
             \n\
             Body:\n{body}",
            from = msg.from,
            subject = msg.subject,
            body = truncate(&msg.body_plain, 4000),
        );
        let url = format!("{}/api/generate", self.endpoint);
        let body = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
        });
        let resp: serde_json::Value =
            self.http.post(&url).json(&body).send().await?.json().await?;
        let text = resp["response"].as_str().map(|s| s.trim().to_string());
        Ok(text.filter(|s| !s.is_empty()))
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

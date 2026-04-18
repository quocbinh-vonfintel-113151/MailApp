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
    /// Reduce a product title to 1-3 everyday words ("pimple stickers",
    /// "red ginseng", "water bottle"). Used to annotate Amazon calendar
    /// events with a friendly category next to the full SKU name.
    pub async fn product_category(&self, title: &str) -> anyhow::Result<Option<String>> {
        let prompt = format!(
            "Reduce this product title to 1-3 everyday words -- what \
             you'd call it in conversation. Lowercase unless it's a brand \
             word. No quotes, no period, no prefix like \"it's\". Reply \
             with ONLY the short phrase.\n\
             \n\
             Examples:\n\
             - Mighty Patch Original Hydrocolloid Acne Patches -> pimple stickers\n\
             - Pocheon Korean Red Ginseng Extract 300g(10.6oz) -> red ginseng\n\
             - Kotex U by Tampons Super Absorbency 36 ct -> tampons\n\
             - Anker USB-C Hub 7-in-1 Dongle -> USB hub\n\
             - Hydro Flask 32oz Wide Mouth Insulated Water Bottle -> water bottle\n\
             - Apple AirPods Pro (2nd Generation) -> airpods\n\
             - Lodge 10.25-inch Cast Iron Skillet Pre-Seasoned -> cast iron pan\n\
             \n\
             Title: {title}"
        );
        let url = format!("{}/api/generate", self.endpoint);
        let body = serde_json::json!({
            "model": self.model,
            "prompt": prompt,
            "stream": false,
        });
        let resp: serde_json::Value =
            self.http.post(&url).json(&body).send().await?.json().await?;
        let raw = resp["response"].as_str().map(|s| s.trim().to_string());
        // Keep only short, clean output; reject "I don't know" / multi-
        // sentence replies from the model.
        Ok(raw.and_then(|s| {
            let s = s.trim_matches(|c: char| c == '"' || c == '.' || c == '\'').trim();
            if s.is_empty() || s.len() > 40 || s.contains('\n') || s.contains('.') {
                None
            } else {
                Some(s.to_string())
            }
        }))
    }

    /// Generate a 1–3 sentence plain-prose summary for messages that the
    /// rules classifier labeled without an LLM call. Returns None when the
    /// model produces an empty string (rather than forcing the caller to
    /// treat whitespace as a real TL;DR).
    pub async fn summarize(&self, msg: &RawMessage) -> anyhow::Result<Option<String>> {
        let prompt = format!(
            "Summarize this email as one casual sentence, like you're \
             telling a friend what just came in. ONE short sentence. Skip \
             corporate language. No preamble. No \"the email says\" / \
             \"this message\". No quotes. Do not repeat the subject verbatim.\n\
             \n\
             If it's an order or delivery, name the specific item in \
             everyday language -- what you'd actually call it in conversation, \
             NOT the full product title. Translate brand / scientific names \
             to their common-use noun:\n\
             - \"Mighty Patch Original\" -> \"pimple stickers\"\n\
             - \"Pocheon Korean Red Ginseng Extract\" -> \"red ginseng\"\n\
             - \"Kotex U by Tampons\" -> \"tampons\"\n\
             - \"Anker USB-C Hub 7-in-1\" -> \"USB hub\"\n\
             - \"Hydro Flask 32oz Wide Mouth\" -> \"water bottle\"\n\
             \n\
             Good examples (match this tone AND this specificity):\n\
             - Your red ginseng ships Wednesday.\n\
             - Your pimple stickers arrive Monday.\n\
             - Your tampons arrived.\n\
             - Your USB hub shipped, arrives Friday.\n\
             - Alteryx wants to schedule an interview.\n\
             - Your $42 Spotify bill is due Friday.\n\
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
        "Classify this email into exactly one of four labels. The key test \
         for `respond` is: does the recipient need to do SOMETHING in reply?\n\
         \n\
         - respond: YOU (the recipient) need to reply or take concrete action. \
           Real examples:\n\
             * A recruiter asks for a time that works.\n\
             * A person asks a question expecting an answer.\n\
             * An unpaid invoice has a due date.\n\
             * A document needs your signature.\n\
           Do NOT label respond just because the word appears. If the email \
           SAYS \"do not respond\" / \"no reply needed\" / is a notification, \
           automated confirmation, receipt, marketing blast, or test message \
           with no real ask — it is NOT respond.\n\
         \n\
         - important: important but informational, no reply needed. Security \
           alerts, policy updates, lease notices, legal notices, shipping \
           updates you're tracking.\n\
         \n\
         - archive: past-tense transaction records. Paid invoices, order \
           confirmations, delivery receipts, subscription charges.\n\
         \n\
         - other: newsletters, promotions, bulk mail, casual updates, test \
           messages that don't ask anything, anything that clearly says it \
           doesn't need a reply.\n\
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

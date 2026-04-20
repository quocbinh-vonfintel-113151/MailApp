//! Thin wrapper over the Gmail REST API scoped to a single account.
//!
//! `get_profile` returns the current `historyId` — used to seed a new
//! account so that polling starts "from now" without backfilling the
//! inbox. `history_list` pages through `users.history.list` (type
//! `messageAdded`) and returns the collected message IDs plus the
//! latest historyId to persist. `get_message` fetches a message with
//! `format=raw` and hands the base64url RFC822 body to `mail-parser`
//! for subject/from/body extraction; `internalDate` (ms since epoch)
//! is the authoritative received-at time.
//!
//! Access tokens are pulled from the keychain via
//! [`crate::gmail::oauth::refresh_if_needed`] on every call, so a
//! stale cache refreshes itself transparently.

use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::accounts::Account;
use crate::gmail::oauth;

const API_BASE: &str = "https://gmail.googleapis.com/gmail/v1/users/me";

pub struct GmailClient {
    pub account: Account,
    http: reqwest::Client,
}

#[derive(Debug, Clone)]
pub struct RawMessage {
    pub id: String,
    pub thread_id: String,
    pub subject: String,
    pub from: String,
    pub snippet: String,
    pub received_at: String,
    pub raw_headers: Vec<(String, String)>,
    pub body_plain: String,
    pub body_html: Option<String>,
    /// Gmail system labels on the message, e.g. `INBOX`, `SENT`, `DRAFT`,
    /// `UNREAD`, `CATEGORY_PERSONAL`. The worker uses these to filter out
    /// drafts and outgoing-only copies.
    pub label_ids: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct Profile {
    #[serde(rename = "emailAddress")]
    pub email_address: String,
    #[serde(rename = "historyId")]
    pub history_id: String,
}

#[derive(Debug, Deserialize)]
struct HistoryListResp {
    #[serde(default)]
    history: Vec<HistoryEntry>,
    #[serde(rename = "nextPageToken", default)]
    next_page_token: Option<String>,
    #[serde(rename = "historyId", default)]
    history_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HistoryEntry {
    #[serde(rename = "messagesAdded", default)]
    messages_added: Vec<MessagesAdded>,
}

#[derive(Debug, Deserialize)]
struct MessagesAdded {
    message: MessageRef,
}

#[derive(Debug, Deserialize)]
struct MessageRef {
    id: String,
}

#[derive(Debug, Deserialize)]
struct MessageResp {
    id: String,
    #[serde(rename = "threadId")]
    thread_id: String,
    #[serde(default)]
    snippet: Option<String>,
    #[serde(rename = "internalDate", default)]
    internal_date: Option<String>,
    #[serde(default)]
    raw: Option<String>,
    #[serde(rename = "labelIds", default)]
    label_ids: Vec<String>,
}

impl GmailClient {
    pub fn new(account: Account) -> Self {
        Self {
            account,
            http: reqwest::Client::new(),
        }
    }

    async fn bearer(&self) -> Result<String> {
        oauth::refresh_if_needed(&self.account.email).await
    }

    pub async fn get_profile(&self) -> Result<Profile> {
        let token = self.bearer().await?;
        let resp = self
            .http
            .get(format!("{API_BASE}/profile"))
            .bearer_auth(token)
            .send()
            .await
            .context("users.getProfile request failed")?
            .error_for_status()?
            .json::<Profile>()
            .await
            .context("users.getProfile JSON parse failed")?;
        Ok(resp)
    }

    /// Fetch the most recent message ids via users.messages.list. Used for
    /// one-off backfills (pulling the last N messages without relying on
    /// history.list's "since" semantics). `q` is passed straight to Gmail
    /// and can be empty for "everything in INBOX".
    pub async fn messages_list(&self, q: &str, max_results: u32) -> Result<Vec<String>> {
        #[derive(Deserialize)]
        struct Resp {
            #[serde(default)]
            messages: Vec<MessageRef>,
        }
        let token = self.bearer().await?;
        let resp: Resp = self
            .http
            .get(format!("{API_BASE}/messages"))
            .bearer_auth(token)
            .query(&[
                ("maxResults", max_results.to_string()),
                ("q", q.to_string()),
                ("labelIds", "INBOX".to_string()),
            ])
            .send()
            .await
            .context("users.messages.list request failed")?
            .error_for_status()?
            .json()
            .await
            .context("users.messages.list JSON parse failed")?;
        Ok(resp.messages.into_iter().map(|m| m.id).collect())
    }

    /// Page through `users.history.list` from `start_history_id`, collecting
    /// IDs of messages added since. Returns `(ids, latest_history_id)` where
    /// `latest_history_id` is suitable for the next poll's `startHistoryId`.
    pub async fn history_list(&self, start_history_id: &str) -> Result<(Vec<String>, String)> {
        let token = self.bearer().await?;
        let mut ids = Vec::new();
        let mut page_token: Option<String> = None;
        let mut latest_history_id = start_history_id.to_string();

        loop {
            let mut req = self
                .http
                .get(format!("{API_BASE}/history"))
                .bearer_auth(&token)
                .query(&[
                    ("startHistoryId", start_history_id),
                    ("historyTypes", "messageAdded"),
                    // Scope to INBOX so spam/trash additions never surface.
                    ("labelId", "INBOX"),
                ]);
            if let Some(tok) = page_token.as_deref() {
                req = req.query(&[("pageToken", tok)]);
            }
            let resp: HistoryListResp = req
                .send()
                .await
                .context("users.history.list request failed")?
                .error_for_status()?
                .json()
                .await
                .context("users.history.list JSON parse failed")?;

            for entry in resp.history {
                for added in entry.messages_added {
                    ids.push(added.message.id);
                }
            }
            if let Some(hid) = resp.history_id {
                latest_history_id = hid;
            }
            match resp.next_page_token {
                Some(tok) => page_token = Some(tok),
                None => break,
            }
        }

        Ok((ids, latest_history_id))
    }

    pub async fn get_message(&self, id: &str) -> Result<RawMessage> {
        let token = self.bearer().await?;
        let resp: MessageResp = self
            .http
            .get(format!("{API_BASE}/messages/{id}"))
            .bearer_auth(token)
            .query(&[("format", "raw")])
            .send()
            .await
            .context("users.messages.get request failed")?
            .error_for_status()?
            .json()
            .await
            .context("users.messages.get JSON parse failed")?;

        let raw_b64 = resp
            .raw
            .ok_or_else(|| anyhow!("messages.get returned no `raw` field"))?;
        // Gmail uses base64url; it may or may not be padded. Strip padding
        // so URL_SAFE_NO_PAD accepts either form.
        let bytes = URL_SAFE_NO_PAD
            .decode(raw_b64.trim_end_matches('='))
            .context("base64url decode of raw message failed")?;

        let received_at = resp
            .internal_date
            .as_deref()
            .and_then(|s| s.parse::<i64>().ok())
            .and_then(DateTime::<Utc>::from_timestamp_millis)
            .map(|dt| dt.to_rfc3339())
            .unwrap_or_else(|| Utc::now().to_rfc3339());

        let snippet = decode_html_entities(resp.snippet.as_deref().unwrap_or_default());
        parse_rfc822(
            &bytes,
            &resp.id,
            &resp.thread_id,
            &snippet,
            received_at,
            resp.label_ids,
        )
    }
}

/// Gmail's `snippet` field is HTML-encoded even though it's nominally plain
/// text -- quotes come back as `&quot;`, ampersands as `&amp;`, etc. Decode
/// the handful of entities Gmail actually emits so they render correctly
/// in the UI. &amp; last so we don't double-decode.
fn decode_html_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

fn parse_rfc822(
    bytes: &[u8],
    id: &str,
    thread_id: &str,
    snippet: &str,
    received_at: String,
    label_ids: Vec<String>,
) -> Result<RawMessage> {
    let msg = mail_parser::MessageParser::default()
        .parse(bytes)
        .ok_or_else(|| anyhow!("mail-parser rejected raw message bytes"))?;

    let subject = msg.subject().unwrap_or_default().to_string();

    let from = msg
        .from()
        .and_then(|list| list.first())
        .and_then(|addr| addr.address.as_ref().map(|s| s.to_string()))
        .unwrap_or_default();

    let raw_headers: Vec<(String, String)> = msg
        .headers()
        .iter()
        .filter_map(|h| {
            let name = h.name.as_str().to_string();
            let value = h.value.as_text().map(|s| s.to_string())?;
            Some((name, value))
        })
        .collect();

    let body_plain = msg.body_text(0).map(|s| s.to_string()).unwrap_or_default();
    let body_html = msg.body_html(0).map(|s| s.to_string());

    Ok(RawMessage {
        id: id.to_string(),
        thread_id: thread_id.to_string(),
        subject,
        from,
        snippet: snippet.to_string(),
        received_at,
        raw_headers,
        body_plain,
        body_html,
        label_ids,
    })
}

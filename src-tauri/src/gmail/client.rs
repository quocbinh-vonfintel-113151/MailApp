//! Thin wrapper over the Gmail REST API scoped to a single account.
//!
//! Stubbed; the real client uses `reqwest` against
//! `https://gmail.googleapis.com/gmail/v1/users/me/...` and refreshes tokens
//! as needed via [`crate::gmail::oauth::refresh_if_needed`].

use crate::accounts::Account;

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
}

impl GmailClient {
    pub fn new(account: Account) -> Self {
        Self {
            account,
            http: reqwest::Client::new(),
        }
    }

    pub async fn history_list(
        &self,
        _start_history_id: &str,
    ) -> anyhow::Result<(Vec<String>, String)> {
        // Returns (new_message_ids, latest_history_id).
        let _ = &self.http;
        anyhow::bail!("history_list not yet implemented")
    }

    pub async fn get_message(&self, _id: &str) -> anyhow::Result<RawMessage> {
        anyhow::bail!("get_message not yet implemented")
    }
}

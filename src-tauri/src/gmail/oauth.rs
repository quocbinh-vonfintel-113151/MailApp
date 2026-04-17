//! OAuth2 loopback flow for Gmail.
//!
//! On first connect we open the system browser to Google's consent screen,
//! receive the code on a localhost redirect, exchange it for a refresh token,
//! and persist the token JSON in the OS keychain keyed by the account email.
//!
//! Implementation is stubbed; the real flow uses `oauth2::basic::BasicClient`
//! + a short-lived `tokio::net::TcpListener` on 127.0.0.1:<random-port>.

use crate::accounts::{keystore, Account};
use tauri::AppHandle;

pub async fn run_flow(_app: &AppHandle) -> anyhow::Result<Account> {
    anyhow::bail!("OAuth flow not yet implemented")
}

#[allow(dead_code)]
pub async fn refresh_if_needed(email: &str) -> anyhow::Result<String> {
    // Load saved token JSON, check `expires_at`, refresh if stale, re-save.
    let token = keystore::load_token(email)?
        .ok_or_else(|| anyhow::anyhow!("no token saved for account"))?;
    Ok(token)
}

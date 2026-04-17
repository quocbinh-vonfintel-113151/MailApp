//! Background polling loop. For each linked account every N minutes:
//!   1. Fetch new messages via `users.history.list`.
//!   2. Classify (rules → LLM fallback).
//!   3. Run event extraction (Amazon → LLM fallback).
//!   4. Persist to SQLite, archive important attachments.
//!   5. Emit one grouped toast per tab.

use std::time::Duration;
use tauri::AppHandle;
use tokio::time::interval;

const POLL_INTERVAL: Duration = Duration::from_secs(60 * 5);

pub fn spawn(app: AppHandle) {
    tokio::spawn(async move {
        let mut ticker = interval(POLL_INTERVAL);
        ticker.tick().await; // consume the immediate first tick
        loop {
            ticker.tick().await;
            if let Err(e) = run_cycle(&app).await {
                tracing::warn!(error = %e, "poll cycle failed");
            }
        }
    });
}

async fn run_cycle(_app: &AppHandle) -> anyhow::Result<()> {
    let accounts = crate::accounts::list()?;
    for acct in accounts {
        tracing::debug!(email = %acct.email, "polling account");
        // TODO: fetch + classify + extract + persist + notify.
    }
    Ok(())
}

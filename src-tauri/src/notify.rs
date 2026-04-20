//! Grouped toast notifications. After each poll cycle, one toast is emitted
//! per label whose count changed AND merits a ping: `respond` and
//! `important`. `archive` and `other` are silent — those buckets are
//! informational by definition. Calendar events get their own toast.

use std::collections::HashMap;
use tauri::AppHandle;
use tauri_plugin_notification::NotificationExt;

#[derive(Default, Debug, Clone)]
pub struct CycleDelta {
    pub per_label: HashMap<String, u32>,
    pub calendar_events: u32,
}

pub fn emit_grouped(app: &AppHandle, delta: &CycleDelta) -> anyhow::Result<()> {
    for (label, count) in &delta.per_label {
        if *count == 0 {
            continue;
        }
        let (title, body) = match label.as_str() {
            "respond" => ("Needs reply", plural(*count, "new message awaiting a response")),
            "important" => ("Important", plural(*count, "new important email")),
            // archive and other are silent by design
            _ => continue,
        };
        app.notification()
            .builder()
            .title(title)
            .body(body)
            .show()?;
        // The "respond" per-message push is fired inline in worker.rs
        // process_message when a message newly enters the respond bucket
        // -- carrying its own tldr so the phone push is actionable.
        // No aggregate per-cycle push here.
    }
    if delta.calendar_events > 0 {
        app.notification()
            .builder()
            .title("Calendar")
            .body(plural(delta.calendar_events, "new or updated event"))
            .show()?;
    }
    Ok(())
}

/// Fire an async ntfy push with the given title + body iff push is
/// enabled in settings and a topic URL is configured. Returns
/// immediately -- the HTTP request runs on the async runtime so slow
/// or flaky ntfy doesn't stall the worker. Errors are logged at warn.
pub fn try_push(title: &str, body: &str) {
    let settings = match crate::store::get_push_settings() {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(error = %e, "get_push_settings failed; skipping push");
            return;
        }
    };
    if !settings.enabled || settings.ntfy_topic.trim().is_empty() {
        return;
    }
    let topic = settings.ntfy_topic.clone();
    let title = title.to_string();
    let body = body.to_string();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = send_ntfy(&topic, &title, &body).await {
            tracing::warn!(error = %e, "ntfy push failed");
        }
    });
}

/// Post a single notification to an ntfy topic. Short timeout so a
/// network hiccup doesn't wedge the worker.
pub async fn send_ntfy(topic_url: &str, title: &str, body: &str) -> anyhow::Result<()> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()?;
    client
        .post(topic_url)
        .header("Title", title)
        .header("Priority", "default")
        .body(body.to_string())
        .send()
        .await?
        .error_for_status()?;
    Ok(())
}

fn plural(n: u32, base: &str) -> String {
    if n == 1 {
        format!("1 {base}")
    } else {
        format!("{n} {base}s")
    }
}

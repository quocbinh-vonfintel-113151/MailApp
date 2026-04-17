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

fn plural(n: u32, base: &str) -> String {
    if n == 1 {
        format!("1 {base}")
    } else {
        format!("{n} {base}s")
    }
}

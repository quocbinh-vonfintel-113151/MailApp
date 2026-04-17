//! Grouped toast notifications. After each poll cycle, one toast is emitted
//! per tab (`important`, `amazon`, `calendar`) whose count changed. Junk is
//! intentionally silent.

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
        if *count == 0 || label == "junk" {
            continue;
        }
        let (title, body) = match label.as_str() {
            "important" => ("Important matters".to_string(), plural(*count, "new important email")),
            "amazon" => ("Amazon orders".to_string(), plural(*count, "new Amazon order")),
            "other" => ("New mail".to_string(), plural(*count, "new email")),
            _ => (label.clone(), plural(*count, "new email")),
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

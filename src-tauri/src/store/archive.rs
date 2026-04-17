//! Save "super-important" attachments (lease, tax, legal) to
//! `%APPDATA%\MailApp\archive\<label>\` and index them in `archive_items`.

use once_cell::sync::Lazy;
use regex::Regex;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

static IMPORTANT_FILENAME: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(lease|contract|agreement|tax|w-?2|1099|deed|will|invoice)\b")
        .expect("valid regex")
});

pub fn is_important(filename: &str, mime: &str) -> bool {
    mime.eq_ignore_ascii_case("application/pdf") && IMPORTANT_FILENAME.is_match(filename)
}

pub fn save(
    app: &AppHandle,
    account_id: i64,
    msg_id: &str,
    label: &str,
    filename: &str,
    bytes: &[u8],
) -> anyhow::Result<PathBuf> {
    let dir: PathBuf = app
        .path()
        .app_data_dir()
        .map_err(|e| anyhow::anyhow!("no app_data_dir: {e}"))?
        .join("archive")
        .join(sanitize(label));
    std::fs::create_dir_all(&dir)?;

    let target = unique_path(&dir, filename);
    std::fs::write(&target, bytes)?;

    let now = chrono::Utc::now().to_rfc3339();
    let target_str = target.to_string_lossy().to_string();
    crate::store::db::with_conn(|conn| {
        conn.execute(
            "INSERT INTO archive_items (account_id, msg_id, filename, disk_path, saved_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            rusqlite::params![account_id, msg_id, filename, target_str, now],
        )?;
        Ok(())
    })?;

    Ok(target)
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' })
        .collect()
}

fn unique_path(dir: &Path, filename: &str) -> PathBuf {
    let mut candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    for n in 1..1000 {
        let name = if ext.is_empty() {
            format!("{stem}-{n}")
        } else {
            format!("{stem}-{n}.{ext}")
        };
        candidate = dir.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    candidate
}

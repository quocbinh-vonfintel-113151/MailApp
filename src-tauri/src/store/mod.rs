pub mod archive;
pub mod db;

use crate::accounts::AccountScope;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageSummary {
    pub id: String,
    pub account_id: i64,
    pub subject: String,
    pub from: String,
    pub snippet: String,
    pub tldr: Option<String>,
    pub label: String,
    pub received_at: String,
    pub seen: bool,
}

/// Count of unseen messages per label -- a message is unseen when its
/// `seen_at` column is NULL. Messages are marked seen when the user opens
/// them or clicks the mark-seen affordance in the UI.
pub fn unread_counts() -> anyhow::Result<HashMap<String, u32>> {
    db::with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT label, COUNT(*) AS n
             FROM messages
             WHERE seen_at IS NULL
             GROUP BY label",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u32))
            })?
            .collect::<Result<HashMap<_, _>, _>>()?;
        Ok(rows)
    })
}

pub fn mark_message_seen(account_id: i64, msg_id: &str) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE messages SET seen_at = ?1
             WHERE account_id = ?2 AND id = ?3 AND seen_at IS NULL",
            rusqlite::params![now, account_id, msg_id],
        )?;
        Ok(())
    })
}

pub fn mark_message_unseen(account_id: i64, msg_id: &str) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        conn.execute(
            "UPDATE messages SET seen_at = NULL
             WHERE account_id = ?1 AND id = ?2",
            rusqlite::params![account_id, msg_id],
        )?;
        Ok(())
    })
}

/// One-time cleanup for Amazon calendar events stored before the parser
/// started using the item name as the title. Walks every `amazon_*` event,
/// re-extracts the item name from its source message's subject, and
/// updates the title + HTML-decodes the description's stored snippet.
/// Idempotent: rows that already have a non-"Order..." title get skipped.
pub fn backfill_amazon_event_titles() -> anyhow::Result<u32> {
    let mut updated: u32 = 0;
    db::with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT e.id, e.title, m.subject, m.snippet
             FROM events e
             JOIN messages m
               ON m.account_id = e.account_id AND m.id = e.source_msg_id
             WHERE e.kind LIKE 'amazon_%'",
        )?;
        let rows: Vec<(i64, String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        for (id, old_title, subject, snippet) in rows {
            let item = crate::events::amazon::item_name_from_subject(&subject);
            // Skip rows already migrated: their title no longer starts with
            // "Order " (e.g. a raw subject fallback or item name).
            if !old_title.starts_with("Order ") && item.as_deref() != Some(old_title.as_str()) {
                continue;
            }
            let new_title = item.clone().unwrap_or_else(|| subject.clone());
            let order_suffix = old_title.strip_prefix("Order ").unwrap_or("");
            let new_desc = if !order_suffix.is_empty() {
                format!("Order {order_suffix}")
            } else {
                decode_basic_html_entities(&snippet)
            };
            conn.execute(
                "UPDATE events SET title = ?1, description = ?2 WHERE id = ?3",
                rusqlite::params![new_title, new_desc, id],
            )?;
            updated += 1;
        }
        Ok(())
    })?;
    Ok(updated)
}

/// Local copy of the snippet decoder so we don't have to make gmail::client's
/// version public just for this migration path.
fn decode_basic_html_entities(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// Empty the "other" label of anything older than 24 h. Called every poll
/// cycle; idempotent. Covers newsletters that have been sitting around and
/// messages the user sent to the trash (Delete = reclassify to other).
pub fn purge_stale_other() -> anyhow::Result<u32> {
    db::with_conn(|conn| {
        let cutoff = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
        let n = conn.execute(
            "DELETE FROM messages WHERE label = 'other' AND received_at < ?1",
            rusqlite::params![cutoff],
        )?;
        Ok(n as u32)
    })
}

/// Manually move a message to a different label. Used by the drag-and-drop
/// reclassifier so the user can correct a bad LLM decision.
pub fn reclassify_message(account_id: i64, msg_id: &str, label: &str) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        conn.execute(
            "UPDATE messages SET label = ?1 WHERE account_id = ?2 AND id = ?3",
            rusqlite::params![label, account_id, msg_id],
        )?;
        Ok(())
    })
}

pub fn mark_tab_seen(label: &str) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO tab_state (label, seen_at) VALUES (?1, ?2)
             ON CONFLICT(label) DO UPDATE SET seen_at = excluded.seen_at",
            rusqlite::params![label, now],
        )?;
        Ok(())
    })
}

pub fn list_messages(scope: &AccountScope, label: &str) -> anyhow::Result<Vec<MessageSummary>> {
    let (acct_filter, acct_params) = scope.sql_filter();
    // Self-sent mail shows up in Gmail twice -- once in Sent, once in Inbox --
    // as two message IDs sharing a thread_id. Correlated MAX(received_at)
    // picks one row per (account, thread, label) so the list view doesn't
    // duplicate.
    let sql = format!(
        "SELECT id, account_id, subject, from_addr, snippet, tldr, label,
                received_at, seen_at IS NOT NULL AS seen
         FROM messages m
         WHERE {acct_filter} AND label = ?{p}
           AND received_at = (
             SELECT MAX(received_at) FROM messages m2
             WHERE m2.account_id = m.account_id
               AND m2.thread_id  = m.thread_id
               AND m2.label      = m.label
           )
         ORDER BY received_at DESC
         LIMIT 200",
        p = acct_params.len() + 1,
    );
    db::with_conn(|conn| {
        let mut stmt = conn.prepare(&sql)?;
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = acct_params
            .into_iter()
            .map(|v| Box::new(v) as Box<dyn rusqlite::ToSql>)
            .collect();
        params.push(Box::new(label.to_string()));
        let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|b| b.as_ref()).collect();
        let rows = stmt
            .query_map(param_refs.as_slice(), |row| {
                Ok(MessageSummary {
                    id: row.get(0)?,
                    account_id: row.get(1)?,
                    subject: row.get(2)?,
                    from: row.get(3)?,
                    snippet: row.get(4)?,
                    tldr: row.get(5)?,
                    label: row.get(6)?,
                    received_at: row.get(7)?,
                    seen: row.get::<_, i64>(8)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}

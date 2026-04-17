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
}

/// Count of messages per label whose `received_at` is newer than the last
/// time the user opened that tab. Tabs with no `tab_state` row default to
/// "never opened" (epoch), so they show every message as unread.
pub fn unread_counts() -> anyhow::Result<HashMap<String, u32>> {
    db::with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT m.label, COUNT(*) AS n
             FROM messages m
             LEFT JOIN tab_state t ON t.label = m.label
             WHERE m.received_at > COALESCE(t.seen_at, '1970-01-01T00:00:00Z')
             GROUP BY m.label",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as u32))
            })?
            .collect::<Result<HashMap<_, _>, _>>()?;
        Ok(rows)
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
        "SELECT id, account_id, subject, from_addr, snippet, tldr, label, received_at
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
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}

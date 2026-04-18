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

/// Count of unseen messages per label. Applies the same dedupe as
/// list_messages (one row per (account, thread, label) via MAX(received_at))
/// so the badge never claims there are more unread messages than the list
/// actually displays.
pub fn unread_counts() -> anyhow::Result<HashMap<String, u32>> {
    db::with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT label, COUNT(*) AS n
             FROM messages m
             WHERE seen_at IS NULL
               AND received_at = (
                 SELECT MAX(received_at) FROM messages m2
                 WHERE m2.account_id = m.account_id
                   AND m2.thread_id  = m.thread_id
                   AND m2.label      = m.label
               )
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
            "SELECT e.id, e.title, e.date, m.subject, m.snippet, m.received_at
             FROM events e
             JOIN messages m
               ON m.account_id = e.account_id AND m.id = e.source_msg_id
             WHERE e.kind LIKE 'amazon_%'",
        )?;
        let rows: Vec<(i64, String, String, String, String, String)> = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);
        for (id, old_title, stored_date, subject, snippet, received_at) in rows {
            let item = crate::events::amazon::item_name_from_subject(&subject);
            let title_needs_fix = old_title.starts_with("Order ")
                || item.as_deref() == Some(old_title.as_str());

            // Date may have been stored as UTC-sliced received_at. If the
            // stored date equals that (i.e. the fallback path, not the
            // ARRIVING regex), re-derive it in local time.
            let utc_prefix: String = received_at.chars().take(10).collect();
            let local_date = chrono::DateTime::parse_from_rfc3339(&received_at)
                .ok()
                .map(|dt| {
                    dt.with_timezone(&chrono::Local)
                        .format("%Y-%m-%d")
                        .to_string()
                });
            let new_date = if stored_date == utc_prefix {
                local_date.clone()
            } else {
                None
            };

            // Nothing to do if the title is already item-style AND the
            // date looks explicit (didn't match the UTC fallback).
            if !title_needs_fix && new_date.is_none() {
                continue;
            }

            let new_title = if title_needs_fix {
                item.clone().unwrap_or_else(|| subject.clone())
            } else {
                old_title.clone()
            };
            let new_desc = if let Some(suffix) = old_title.strip_prefix("Order ") {
                format!("Order {suffix}")
            } else {
                decode_basic_html_entities(&snippet)
            };
            let final_date = new_date.unwrap_or(stored_date);

            conn.execute(
                "UPDATE events
                 SET title = ?1, description = ?2, date = ?3
                 WHERE id = ?4",
                rusqlite::params![new_title, new_desc, final_date, id],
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

/// When an Amazon delivery email arrives, upgrade the prior amazon_pending
/// event in place: keep its original date (the order day), flip its kind to
/// amazon_delivered, and rewrite its description to span both ordered +
/// delivered dates. Also removes any amazon_arriving (estimated-arrival)
/// event for the same order so the green dot vanishes once it's in hand.
///
/// Matches first by Gmail thread, then by case-insensitive item title
/// (within the last 60 days) for orders where the delivery email lands on
/// a different thread from the order confirmation. Returns true if at
/// least one pending row was upgraded.
pub fn upgrade_amazon_pending_in_thread(
    account_id: i64,
    thread_id: &str,
    new_msg_id: &str,
    ev: &crate::events::extract::ExtractedEvent,
) -> anyhow::Result<bool> {
    db::with_conn(|conn| {
        // Candidate pending rows: prefer same-thread, then title match in
        // the last 60 days. Collect the IDs + their original dates so we
        // can compose "Ordered on X, Delivered on Y" per row.
        let mut rows: Vec<(i64, String)> = Vec::new();
        {
            let mut stmt = conn.prepare(
                "SELECT e.id, e.date
                 FROM events e
                 JOIN messages m
                   ON m.account_id = e.account_id AND m.id = e.source_msg_id
                 WHERE e.account_id = ?1
                   AND m.thread_id  = ?2
                   AND e.kind       = 'amazon_pending'",
            )?;
            for r in stmt.query_map(rusqlite::params![account_id, thread_id], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })? {
                rows.push(r?);
            }
        }
        if rows.is_empty() {
            // Fall back to title match -- Amazon sometimes threads the
            // delivery email separately from the order confirmation.
            let sixty_days_ago = (chrono::Utc::now() - chrono::Duration::days(60))
                .format("%Y-%m-%d")
                .to_string();
            let mut stmt = conn.prepare(
                "SELECT id, date FROM events
                 WHERE account_id = ?1
                   AND kind = 'amazon_pending'
                   AND LOWER(TRIM(title)) = LOWER(TRIM(?2))
                   AND date >= ?3",
            )?;
            for r in stmt.query_map(
                rusqlite::params![account_id, ev.title, sixty_days_ago],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
            )? {
                rows.push(r?);
            }
        }
        if rows.is_empty() {
            return Ok(false);
        }

        let now = chrono::Utc::now().to_rfc3339();
        for (id, original_date) in &rows {
            let desc = format!(
                "Ordered on {original_date} · Delivered on {delivery}{extra}",
                delivery = ev.date,
                extra = ev
                    .description
                    .as_deref()
                    .map(|d| if d.starts_with("Order ") { format!("\n{d}") } else { String::new() })
                    .unwrap_or_default(),
            );
            conn.execute(
                "UPDATE events
                 SET source_msg_id = ?1,
                     kind          = 'amazon_delivered',
                     title         = ?2,
                     description   = ?3,
                     status        = 'delivered',
                     updated_at    = ?4
                 WHERE id = ?5",
                rusqlite::params![new_msg_id, ev.title, desc, now, id],
            )?;
        }

        // Remove any arriving-estimate events for the same thread OR title
        // so the green dot disappears once we know the package is here.
        conn.execute(
            "DELETE FROM events
             WHERE account_id = ?1
               AND kind       = 'amazon_arriving'
               AND (
                 source_msg_id IN (
                   SELECT m.id FROM messages m
                   WHERE m.account_id = ?1 AND m.thread_id = ?2
                 )
                 OR LOWER(TRIM(title)) = LOWER(TRIM(?3))
               )",
            rusqlite::params![account_id, thread_id, ev.title],
        )?;

        Ok(true)
    })
}

/// One-time reconciliation of existing pending/delivered pairs from before
/// the in-place upgrade logic landed. For each standalone amazon_delivered
/// event, find any amazon_pending event on the same thread or with a
/// matching title (within the 60-day window the upgrade path uses) and
/// fold them together: the pending row flips to amazon_delivered with a
/// combined description, any amazon_arriving row for the same order gets
/// removed, and the now-redundant standalone delivered event is deleted.
/// Idempotent -- after the first run there are no pending rows left that
/// pair with a delivered one, so subsequent runs find nothing to do.
pub fn reconcile_delivered_pending_pairs() -> anyhow::Result<u32> {
    let mut updated: u32 = 0;
    db::with_conn(|conn| {
        // Snapshot of delivered events to inspect. Drop the prepared
        // statement before the loop so subsequent UPDATE/DELETEs can reuse
        // the connection.
        let mut stmt = conn.prepare(
            "SELECT e.id, e.account_id, e.title, e.date, m.thread_id
             FROM events e
             LEFT JOIN messages m
               ON m.account_id = e.account_id AND m.id = e.source_msg_id
             WHERE e.kind = 'amazon_delivered'",
        )?;
        let delivered: Vec<(i64, i64, String, String, Option<String>)> = stmt
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        let sixty_days_ago = (chrono::Utc::now() - chrono::Duration::days(60))
            .format("%Y-%m-%d")
            .to_string();
        let now = chrono::Utc::now().to_rfc3339();

        for (del_id, acct_id, title, delivery_date, thread_id_opt) in delivered {
            // Gather candidate pending rows by thread match first.
            let mut rows: Vec<(i64, String)> = Vec::new();
            if let Some(thread_id) = thread_id_opt.as_deref() {
                let mut stmt = conn.prepare(
                    "SELECT e.id, e.date
                     FROM events e
                     JOIN messages m
                       ON m.account_id = e.account_id AND m.id = e.source_msg_id
                     WHERE e.account_id = ?1
                       AND m.thread_id  = ?2
                       AND e.kind       = 'amazon_pending'",
                )?;
                for r in stmt.query_map(rusqlite::params![acct_id, thread_id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })? {
                    rows.push(r?);
                }
            }
            if rows.is_empty() {
                let mut stmt = conn.prepare(
                    "SELECT id, date FROM events
                     WHERE account_id = ?1
                       AND kind = 'amazon_pending'
                       AND LOWER(TRIM(title)) = LOWER(TRIM(?2))
                       AND date >= ?3
                       AND date <= ?4",
                )?;
                for r in stmt.query_map(
                    rusqlite::params![acct_id, title, sixty_days_ago, delivery_date],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
                )? {
                    rows.push(r?);
                }
            }
            if rows.is_empty() {
                continue; // no pair to fold together; leave the delivered row alone
            }

            for (pending_id, original_date) in &rows {
                let desc = format!(
                    "Ordered on {original_date} · Delivered on {delivery_date}",
                );
                conn.execute(
                    "UPDATE events
                     SET kind        = 'amazon_delivered',
                         title       = ?1,
                         description = ?2,
                         status      = 'delivered',
                         updated_at  = ?3
                     WHERE id = ?4",
                    rusqlite::params![title, desc, now, pending_id],
                )?;
                updated += 1;
            }

            // Clean up arriving estimates for the same thread/title.
            let thread_id_for_sql = thread_id_opt.as_deref().unwrap_or("");
            conn.execute(
                "DELETE FROM events
                 WHERE account_id = ?1
                   AND kind       = 'amazon_arriving'
                   AND (
                     source_msg_id IN (
                       SELECT m.id FROM messages m
                       WHERE m.account_id = ?1 AND m.thread_id = ?2
                     )
                     OR LOWER(TRIM(title)) = LOWER(TRIM(?3))
                   )",
                rusqlite::params![acct_id, thread_id_for_sql, title],
            )?;

            // Delete the now-redundant standalone delivered event -- its
            // info is fully captured in the upgraded (originally pending)
            // row.
            conn.execute("DELETE FROM events WHERE id = ?1", rusqlite::params![del_id])?;
        }
        Ok(())
    })?;
    Ok(updated)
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

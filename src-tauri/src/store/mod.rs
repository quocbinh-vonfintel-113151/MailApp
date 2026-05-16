pub mod archive;
pub mod db;

use crate::accounts::AccountScope;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// User-configurable push-notification preferences. Stored in the
/// generic `settings` key/value table (keys `push.enabled` /
/// `push.ntfy_topic`) so future pref additions don't require schema
/// churn.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PushSettings {
    pub enabled: bool,
    pub ntfy_topic: String,
}

pub fn get_push_settings() -> anyhow::Result<PushSettings> {
    db::with_conn(|conn| {
        let read = |k: &str| -> anyhow::Result<Option<String>> {
            use rusqlite::OptionalExtension;
            let v: Option<String> = conn
                .query_row(
                    "SELECT value FROM settings WHERE key = ?1",
                    rusqlite::params![k],
                    |r| r.get(0),
                )
                .optional()?;
            Ok(v)
        };
        let enabled = read("push.enabled")?.as_deref() == Some("1");
        let ntfy_topic = read("push.ntfy_topic")?.unwrap_or_default();
        Ok(PushSettings { enabled, ntfy_topic })
    })
}

pub fn set_push_settings(s: &PushSettings) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        let enabled_str = if s.enabled { "1" } else { "0" };
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params!["push.enabled", enabled_str],
        )?;
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            rusqlite::params!["push.ntfy_topic", s.ntfy_topic],
        )?;
        Ok(())
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageSummary {
    pub id: String,
    pub account_id: i64,
    pub subject: String,
    pub from: String,
    pub snippet: String,
    /// Full plain-text body. Populated on ingest in
    /// worker.rs::upsert_message. Older rows ingested before the
    /// body_plain column migration have None; the detail pane falls
    /// back to `snippet` when this is missing.
    pub body_plain: Option<String>,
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
        // Candidate pending rows: prefer order_id match, then thread
        // match, then title match within the last 60 days. Collect IDs
        // + their original dates so we can compose
        // "Ordered on X, Delivered on Y" per row.
        let mut rows: Vec<(i64, String)> = Vec::new();
        let ev_order_id = extract_order_id(ev.description.as_deref());
        if let Some(oid) = ev_order_id.as_deref() {
            let mut stmt = conn.prepare(
                "SELECT id, date FROM events
                 WHERE account_id = ?1
                   AND kind = 'amazon_pending'
                   AND description LIKE ?2",
            )?;
            let like = format!("%{oid}%");
            for r in stmt.query_map(rusqlite::params![account_id, like], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })? {
                rows.push(r?);
            }
        }
        if rows.is_empty() {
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
            // Final fallback: title match within last 60 days.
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
            // Preserve the order_id line (if any) in the merged
            // description -- order_id is the future dedupe anchor, so
            // losing it turns the row into an opaque legacy record.
            let order_line = ev_order_id
                .as_deref()
                .map(|oid| format!("\nOrder {oid}"))
                .unwrap_or_default();
            let desc = format!(
                "Ordered on {original_date} · Delivered on {delivery}{order_line}",
                delivery = ev.date,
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
        // Pre-pass: for every (account_id, title) that already has a
        // delivered row, delete any amazon_pending / amazon_arriving rows
        // for the same item. This has to run BEFORE the pair-folding
        // logic below -- otherwise the pair-folding UPDATE (pending →
        // delivered) can collide with an already-existing delivered row
        // on UNIQUE(account_id, source_msg_id, kind) and abort the whole
        // function, leaving the DB dirty. This pass also covers the
        // common "Pull last 30 re-parsed an already-delivered order
        // email" case where a fresh pending got inserted alongside an
        // existing delivered.
        {
            let mut stmt = conn.prepare(
                "SELECT DISTINCT e.account_id, m.thread_id
                 FROM events e
                 JOIN messages m
                   ON m.account_id = e.account_id AND m.id = e.source_msg_id
                 WHERE e.kind = 'amazon_delivered'",
            )?;
            let delivered_threads: Vec<(i64, String)> = stmt
                .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            for (acct_id, thread_key) in delivered_threads {
                // Only delete pending/arriving rows whose source message
                // shares the delivered row's thread. Two separate ginseng
                // orders in different threads both stay put.
                let n = conn.execute(
                    "DELETE FROM events
                     WHERE account_id = ?1
                       AND kind IN ('amazon_pending', 'amazon_arriving')
                       AND source_msg_id IN (
                         SELECT m.id FROM messages m
                         WHERE m.account_id = ?1 AND m.thread_id = ?2
                       )",
                    rusqlite::params![acct_id, thread_key],
                )?;
                updated += n as u32;
            }
        }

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
                // Title-match fallback. Use the 60-day window on its own
                // and DO NOT require pending.date <= delivery_date --
                // we've seen cases where the order date reads as a day
                // or two after the recorded delivery date (TZ skew,
                // Amazon re-indexing), and refusing to fold them leaves
                // orphan pending rows on the calendar forever.
                let mut stmt = conn.prepare(
                    "SELECT id, date FROM events
                     WHERE account_id = ?1
                       AND kind = 'amazon_pending'
                       AND LOWER(TRIM(title)) = LOWER(TRIM(?2))
                       AND date >= ?3",
                )?;
                for r in stmt.query_map(
                    rusqlite::params![acct_id, title, sixty_days_ago],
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

        // Second pass: collapse duplicate amazon_delivered rows for the
        // same (account_id, title). This handles the case where a live
        // delivery email inserted a standalone delivered BEFORE the order
        // email's pending row existed -- the standalone never got folded
        // because by the time reconcile sees it, the pending was already
        // upgraded to delivered via upgrade_amazon_pending_in_thread, so
        // the first pass finds no pending to pair with. Keep the row with
        // the "Ordered on X · Delivered on Y" description (the richer
        // reconciled one); drop the rest.
        let mut stmt = conn.prepare(
            "SELECT account_id, LOWER(TRIM(title)) AS k, COUNT(*) AS n
             FROM events
             WHERE kind = 'amazon_delivered'
             GROUP BY account_id, k
             HAVING n > 1",
        )?;
        let dupe_groups: Vec<(i64, String)> = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        drop(stmt);

        for (acct_id, title_key) in dupe_groups {
            // Rows for this group, ordered so "Ordered on...Delivered on..."
            // rows come first, then oldest date, then smallest id. We keep
            // row[0] and delete the rest.
            let mut stmt = conn.prepare(
                "SELECT id, description FROM events
                 WHERE account_id = ?1
                   AND kind = 'amazon_delivered'
                   AND LOWER(TRIM(title)) = ?2
                 ORDER BY
                   CASE WHEN description LIKE 'Ordered on %· Delivered on %' THEN 0 ELSE 1 END,
                   date ASC,
                   id ASC",
            )?;
            let rows: Vec<(i64, Option<String>)> = stmt
                .query_map(rusqlite::params![acct_id, title_key], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            // Before deleting the extras, see if any of them have an Order
            // ID that the keeper is missing. Carry that ID onto the keeper
            // so future backfills can dedupe by order_id against this row
            // -- otherwise Pull-last-N will re-insert the same delivered
            // email as a fresh standalone row on the delivery day.
            if let Some((keeper_id, keeper_desc)) = rows.first() {
                if extract_order_id(keeper_desc.as_deref()).is_none() {
                    for (_id, desc) in rows.iter().skip(1) {
                        if let Some(oid) = extract_order_id(desc.as_deref()) {
                            let new_desc = match keeper_desc.as_deref() {
                                Some(k) => format!("{k}\nOrder {oid}"),
                                None => format!("Order {oid}"),
                            };
                            conn.execute(
                                "UPDATE events SET description = ?1 WHERE id = ?2",
                                rusqlite::params![new_desc, keeper_id],
                            )?;
                            break;
                        }
                    }
                }
            }

            for (id, _desc) in rows.iter().skip(1) {
                conn.execute("DELETE FROM events WHERE id = ?1", rusqlite::params![id])?;
                updated += 1;
            }
        }

        // Pass 3.25: retire amazon_pending rows whose source message
        // was a "Shipped:" / "Arriving" email. Under the current parser
        // those produce an arriving event, never a pending -- so any
        // pending row sourced from a shipment email is a legacy
        // artifact that duplicates the order day's real pending.
        {
            let n = conn.execute(
                "DELETE FROM events
                 WHERE kind = 'amazon_pending'
                   AND source_msg_id IN (
                     SELECT m.id FROM messages m
                     WHERE m.account_id = events.account_id
                       AND (LOWER(m.subject) LIKE 'shipped%'
                            OR LOWER(m.subject) LIKE 'arriving%')
                   )",
                [],
            )?;
            updated += n as u32;
        }

        // Pass 3.25: title + ~7-day-window delivered-delivered merge.
        // Specifically targets: user clicked ✓ manually on an order's
        // pending row (stamping today's date as delivery and losing the
        // Order ID from the description), THEN Amazon's real delivery
        // email arrived a day later and inserted a second delivered
        // row (because the first had no order_id to match against).
        // Result is two delivered rows with the same title a day or
        // two apart. Keep the earlier one (it's the one the user
        // explicitly marked); merge the later one's Order ID into
        // the keeper's description (for future dedupe) and delete it.
        {
            let mut stmt = conn.prepare(
                "SELECT e.id, e.account_id, LOWER(TRIM(e.title)), e.date, e.description
                 FROM events e WHERE e.kind = 'amazon_delivered'",
            )?;
            let rows: Vec<(i64, i64, String, String, Option<String>)> = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            use std::collections::HashMap;
            let mut by_title: HashMap<(i64, String), Vec<(i64, String, Option<String>)>> =
                HashMap::new();
            for (id, acct_id, title_key, date, desc) in rows {
                by_title
                    .entry((acct_id, title_key))
                    .or_default()
                    .push((id, date, desc));
            }

            for ((_acct, _title), mut group) in by_title {
                if group.len() < 2 {
                    continue;
                }
                group.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
                // Keeper is the earliest date (closest to the order
                // day, which is what the user expects).
                let (keeper_id, _keeper_date, keeper_desc) = group[0].clone();
                let rest = &group[1..];
                // Only merge when the extras are within 7 days --
                // otherwise they might be separate orders of the same
                // SKU and we shouldn't collapse them.
                for (id, date, desc) in rest {
                    let within_window = NaiveDate::parse_from_str(&group[0].1, "%Y-%m-%d")
                        .ok()
                        .zip(NaiveDate::parse_from_str(date, "%Y-%m-%d").ok())
                        .map(|(a, b)| (b - a).num_days().abs() <= 7)
                        .unwrap_or(false);
                    if !within_window {
                        continue;
                    }
                    // Carry the extra's Order ID back onto the keeper
                    // if the keeper didn't have one -- future delivery
                    // emails with that order_id will then dedupe.
                    if extract_order_id(keeper_desc.as_deref()).is_none() {
                        if let Some(oid) = extract_order_id(desc.as_deref()) {
                            let new_keeper_desc = match keeper_desc.as_deref() {
                                Some(k) => format!("{k}\nOrder {oid}"),
                                None => format!("Order {oid}"),
                            };
                            conn.execute(
                                "UPDATE events SET description = ?1 WHERE id = ?2",
                                rusqlite::params![new_keeper_desc, keeper_id],
                            )?;
                        }
                    }
                    conn.execute(
                        "DELETE FROM events WHERE id = ?1",
                        rusqlite::params![id],
                    )?;
                    updated += 1;
                }
            }
        }

        // Pass 3.5: Amazon order_id-based dedupe. For every distinct
        // order_id that has a delivered row, delete any other
        // pending/arriving/delivered rows for that same order_id (keep
        // the richest delivered -- the one with "Ordered on X · Delivered
        // on Y" description). This catches the case where Gmail threading
        // didn't line up and the live flow produced multiple rows for
        // what's actually a single Amazon order.
        {
            // Walk all delivered rows, extract order_id from description,
            // group by (account_id, order_id).
            let mut stmt = conn.prepare(
                "SELECT id, account_id, description FROM events
                 WHERE kind = 'amazon_delivered' AND description IS NOT NULL",
            )?;
            let delivered_rows: Vec<(i64, i64, String)> = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            // Map (acct_id, order_id) -> list of delivered event IDs
            use std::collections::HashMap;
            let mut by_order: HashMap<(i64, String), Vec<(i64, String)>> = HashMap::new();
            for (id, acct_id, desc) in delivered_rows {
                if let Some(oid) = extract_order_id(Some(&desc)) {
                    by_order
                        .entry((acct_id, oid))
                        .or_default()
                        .push((id, desc));
                }
            }

            for ((acct_id, oid), mut group) in by_order {
                // Pick the richest delivered to keep: prefer one whose
                // description has the "Ordered on X · Delivered on Y"
                // marker; if tie, smallest id. Delete the rest.
                group.sort_by_key(|(id, desc)| {
                    let richness = if desc.contains("Ordered on ") && desc.contains("Delivered on ") {
                        0
                    } else {
                        1
                    };
                    (richness, *id)
                });
                for (id, _) in group.iter().skip(1) {
                    conn.execute(
                        "DELETE FROM events WHERE id = ?1",
                        rusqlite::params![id],
                    )?;
                    updated += 1;
                }

                // Delete all pending / arriving rows with this same
                // order_id -- they're the order confirmation + shipment
                // artifacts that have already been superseded by the
                // delivered row.
                let like = format!("%{oid}%");
                let n = conn.execute(
                    "DELETE FROM events
                     WHERE account_id = ?1
                       AND kind IN ('amazon_pending', 'amazon_arriving')
                       AND description LIKE ?2",
                    rusqlite::params![acct_id, like],
                )?;
                updated += n as u32;
            }
        }

        // Pass 3.6: collapse duplicate amazon_arriving rows that
        // unambiguously refer to the same Amazon order. "Unambiguous"
        // means they share an extractable order_id OR they sit in the
        // same Gmail thread (title+date alone is NOT enough -- two
        // separate orders of the same item can legitimately arrive on
        // the same day with different order_ids). Keep the row with
        // the richest description (one containing "Order " wins); drop
        // the rest.
        {
            let mut stmt = conn.prepare(
                "SELECT e.id, e.account_id, m.thread_id,
                        COALESCE(e.description, '')
                 FROM events e
                 LEFT JOIN messages m
                   ON m.id = e.source_msg_id
                  AND m.account_id = e.account_id
                 WHERE e.kind = 'amazon_arriving'",
            )?;
            let rows: Vec<(i64, i64, Option<String>, String)> = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            use std::collections::HashMap;
            // (account_id, anchor) -> list of (id, desc). anchor is
            // "oid:<id>" when an order_id is extractable, otherwise
            // "tid:<thread_id>" when a thread_id is known. Rows with
            // neither anchor are left alone (grouped by themselves).
            let mut by_key: HashMap<(i64, String), Vec<(i64, String)>> = HashMap::new();
            let mut unanchored = 0u32;
            for (id, acct_id, thread_id, desc) in rows {
                let anchor = match extract_order_id(Some(&desc)) {
                    Some(oid) => format!("oid:{oid}"),
                    None => match thread_id {
                        Some(t) if !t.is_empty() => format!("tid:{t}"),
                        _ => {
                            unanchored += 1;
                            // Give it a unique key so it's never grouped.
                            format!("row:{id}")
                        }
                    },
                };
                by_key.entry((acct_id, anchor)).or_default().push((id, desc));
            }
            let _ = unanchored; // kept for readability; nothing to log

            for (_key, mut group) in by_key {
                if group.len() < 2 {
                    continue;
                }
                group.sort_by_key(|(id, desc)| {
                    let richness = if desc.contains("Order ") { 0 } else { 1 };
                    (richness, *id)
                });
                for (id, _) in group.iter().skip(1) {
                    conn.execute(
                        "DELETE FROM events WHERE id = ?1",
                        rusqlite::params![id],
                    )?;
                    updated += 1;
                }
            }
        }

        // Pass 3.65: cross-email merge for amazon_arriving rows of the
        // SAME product (title) within a short window (7 days). Only
        // merges groups where at MOST ONE distinct order_id appears --
        // if two rows have different order_ids they're two genuine
        // orders (the "two ginseng" case; do not merge).
        //
        // This catches the case where the Ordered: email's parser
        // extracts "estimated arrival 4/24" but the Shipped: email gets
        // "arriving tomorrow" resolved to 4/23 -- same order, EDD drift.
        // Keeps the row whose description carries the order_id (stable
        // anchor); otherwise the most-recent row wins.
        {
            let mut stmt = conn.prepare(
                "SELECT id, account_id, LOWER(TRIM(title)) AS ntitle,
                        date, COALESCE(description, '')
                 FROM events
                 WHERE kind = 'amazon_arriving'",
            )?;
            let rows: Vec<(i64, i64, String, String, String)> = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            use chrono::NaiveDate;
            use std::collections::HashMap;

            let mut by_title: HashMap<(i64, String), Vec<(i64, Option<String>, String, NaiveDate)>> =
                HashMap::new();
            for (id, acct_id, ntitle, date, desc) in rows {
                let Ok(d) = NaiveDate::parse_from_str(&date, "%Y-%m-%d") else {
                    continue;
                };
                let oid = extract_order_id(Some(&desc));
                by_title
                    .entry((acct_id, ntitle))
                    .or_default()
                    .push((id, oid, desc, d));
            }

            for (_key, mut rows) in by_title {
                if rows.len() < 2 {
                    continue;
                }
                rows.sort_by_key(|(_, _, _, d)| *d);

                // Walk through sorted rows and build clusters where
                // consecutive rows are within 7 days of each other.
                let mut i = 0;
                while i < rows.len() {
                    let mut j = i + 1;
                    while j < rows.len()
                        && (rows[j].3 - rows[i].3).num_days().abs() <= 7
                    {
                        j += 1;
                    }
                    if j - i >= 2 {
                        let cluster: Vec<&(i64, Option<String>, String, NaiveDate)> =
                            rows[i..j].iter().collect();
                        let distinct_ids: std::collections::HashSet<&String> = cluster
                            .iter()
                            .filter_map(|(_, o, _, _)| o.as_ref())
                            .collect();
                        if distinct_ids.len() < 2 {
                            // 0 or 1 order_id -> safe to merge all
                            // rows in this cluster. Keep the one with
                            // the richest anchor (has order_id, or
                            // "Order " in desc, or latest date).
                            let mut sorted = cluster.clone();
                            sorted.sort_by_key(|(id, oid, desc, d)| {
                                let richness = match (oid, desc.contains("Order ")) {
                                    (Some(_), _) => 0,
                                    (None, true) => 1,
                                    (None, false) => 2,
                                };
                                // Prefer the most recent date as a
                                // secondary key (Shipped: emails carry
                                // a fresher EDD than the Ordered:
                                // estimate).
                                (richness, std::cmp::Reverse(*d), *id)
                            });
                            for (id, _, _, _) in sorted.iter().skip(1) {
                                conn.execute(
                                    "DELETE FROM events WHERE id = ?1",
                                    rusqlite::params![id],
                                )?;
                                updated += 1;
                            }
                        }
                    }
                    i = j;
                }
            }
        }

        // Pass 3.75: backfill missing amazon_arriving events. For every
        // amazon_pending row whose description contains
        // "Estimated arrival: YYYY-MM-DD", verify an amazon_arriving
        // sibling exists for the same order_id. Earlier versions of the
        // worker had an overly-aggressive dedupe that blocked the
        // arriving insert when a pending with the same order_id already
        // existed, so some orders have a pending + "Estimated arrival"
        // blurb but no visible hollow dot on the calendar.
        {
            let mut stmt = conn.prepare(
                "SELECT id, account_id, source_msg_id, title, description
                 FROM events
                 WHERE kind = 'amazon_pending'
                   AND description LIKE '%Estimated arrival:%'",
            )?;
            let pendings: Vec<(i64, i64, String, String, Option<String>)> = stmt
                .query_map([], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            let est_re = regex::Regex::new(r"Estimated arrival:\s*(\d{4}-\d{2}-\d{2})")
                .expect("valid regex");
            let now = chrono::Utc::now().to_rfc3339();

            for (_id, acct_id, source_msg_id, title, desc) in pendings {
                let desc_str = match desc.as_deref() {
                    Some(s) => s,
                    None => continue,
                };
                let est_date = match est_re.captures(desc_str).and_then(|c| c.get(1)) {
                    Some(m) => m.as_str().to_string(),
                    None => continue,
                };
                let order_id = extract_order_id(Some(desc_str));

                // Does an arriving already exist for this pending?
                // Anchors (in priority order):
                //   1. order_id match (description LIKE %oid%)
                //   2. same Gmail thread (JOIN messages on source_msg_id
                //      to compare thread_id)
                // Title+date is NOT used here: two distinct orders of
                // the same item can legitimately arrive on the same
                // day with different order_ids, and title-matching
                // would wrongly block the second backfill.
                let oid_like = order_id.as_ref().map(|o| format!("%{o}%"));
                let n: i64 = conn.query_row(
                    "SELECT COUNT(*) FROM events e
                     LEFT JOIN messages ma
                       ON ma.id = e.source_msg_id
                      AND ma.account_id = e.account_id
                     LEFT JOIN messages mp
                       ON mp.id = ?3
                      AND mp.account_id = ?1
                     WHERE e.account_id = ?1
                       AND e.kind = 'amazon_arriving'
                       AND (
                            (?2 IS NOT NULL AND e.description LIKE ?2)
                         OR (ma.thread_id IS NOT NULL
                             AND ma.thread_id = mp.thread_id)
                       )",
                    rusqlite::params![acct_id, oid_like, source_msg_id],
                    |r| r.get(0),
                )?;
                if n > 0 {
                    continue;
                }

                let arr_desc = order_id
                    .map(|oid| format!("Order {oid}"))
                    .unwrap_or_default();
                conn.execute(
                    "INSERT INTO events
                       (account_id, source_msg_id, kind, date, end_date, title,
                        location, description, status, created_at, updated_at)
                     VALUES (?1, ?2, 'amazon_arriving', ?3, NULL, ?4, NULL, ?5,
                             'arriving', ?6, ?6)
                     ON CONFLICT(account_id, source_msg_id, kind) DO NOTHING",
                    rusqlite::params![
                        acct_id,
                        source_msg_id,
                        est_date,
                        title,
                        arr_desc,
                        now,
                    ],
                )?;
                updated += 1;
            }
        }

        // Fourth pass: collapse duplicate amazon_pending and
        // amazon_arriving rows *within the same Gmail thread*. Two
        // rows in the same thread = same order, so the later one
        // (typically from a "Shipped:" email) is redundant. Keep the
        // earliest row (the order day); drop the rest. Title-based
        // dedupe is intentionally NOT used here -- two separate
        // orders of the same item are legitimately distinct and share
        // a title.
        for kind in ["amazon_pending", "amazon_arriving"] {
            let mut stmt = conn.prepare(
                "SELECT e.account_id, m.thread_id, COUNT(*) AS n
                 FROM events e
                 JOIN messages m
                   ON m.account_id = e.account_id AND m.id = e.source_msg_id
                 WHERE e.kind = ?1
                 GROUP BY e.account_id, m.thread_id
                 HAVING n > 1",
            )?;
            let dupe_groups: Vec<(i64, String)> = stmt
                .query_map(rusqlite::params![kind], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            drop(stmt);

            for (acct_id, thread_key) in dupe_groups {
                let mut stmt = conn.prepare(
                    "SELECT e.id FROM events e
                     JOIN messages m
                       ON m.account_id = e.account_id AND m.id = e.source_msg_id
                     WHERE e.account_id = ?1
                       AND e.kind       = ?2
                       AND m.thread_id  = ?3
                     ORDER BY e.date ASC, e.id ASC",
                )?;
                let ids: Vec<i64> = stmt
                    .query_map(
                        rusqlite::params![acct_id, kind, thread_key],
                        |r| r.get::<_, i64>(0),
                    )?
                    .collect::<Result<Vec<_>, _>>()?;
                drop(stmt);

                for id in ids.iter().skip(1) {
                    conn.execute(
                        "DELETE FROM events WHERE id = ?1",
                        rusqlite::params![id],
                    )?;
                    updated += 1;
                }
            }
        }

        Ok(())
    })?;
    Ok(updated)
}

/// Insert a manual calendar event (user-authored via the + flow in the
/// rail). Returns the freshly-inserted row. source_msg_id is synthesized
/// as "manual:{timestamp}" so it remains unique under the
/// UNIQUE(account_id, source_msg_id, kind) constraint.
#[allow(clippy::too_many_arguments)]
pub fn create_manual_event(
    account_id: i64,
    kind: &str,
    date: &str,
    title: &str,
    time: Option<&str>,
    location: Option<&str>,
    notes: Option<&str>,
) -> anyhow::Result<crate::events::Event> {
    db::with_conn(|conn| {
        let now = chrono::Utc::now().to_rfc3339();
        // Unique synthetic source id per create call.
        let source_msg_id = format!(
            "manual:{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        // Description combines Time: line (if provided) with any free-form
        // notes, matching the extractor's convention so EventDetail's
        // parseTime picks it up automatically.
        let description = {
            let mut parts: Vec<String> = Vec::new();
            if let Some(t) = time.filter(|s| !s.is_empty()) {
                parts.push(format!("Time: {t}"));
            }
            if let Some(n) = notes.filter(|s| !s.is_empty()) {
                parts.push(n.to_string());
            }
            if parts.is_empty() {
                None
            } else {
                Some(parts.join("\n"))
            }
        };

        conn.execute(
            "INSERT INTO events
               (account_id, source_msg_id, kind, date, end_date, title,
                location, description, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, 'manual', ?8, ?8)",
            rusqlite::params![
                account_id,
                source_msg_id,
                kind,
                date,
                title,
                location.filter(|s| !s.is_empty()),
                description,
                now,
            ],
        )?;

        let id = conn.last_insert_rowid();
        Ok(crate::events::Event {
            id,
            account_id,
            source_msg_id,
            kind: crate::events::EventKind::from_str(kind),
            date: date.to_string(),
            end_date: None,
            title: title.to_string(),
            location: location.filter(|s| !s.is_empty()).map(str::to_string),
            description,
            status: Some("manual".to_string()),
        })
    })
}

/// Update an existing event row from the edit form. Overwrites kind /
/// date / title / location / description. source_msg_id, account_id,
/// and id stay put.
#[allow(clippy::too_many_arguments)]
pub fn update_manual_event(
    event_id: i64,
    kind: &str,
    date: &str,
    title: &str,
    time: Option<&str>,
    location: Option<&str>,
    notes: Option<&str>,
) -> anyhow::Result<crate::events::Event> {
    db::with_conn(|conn| {
        let now = chrono::Utc::now().to_rfc3339();
        let description = {
            let mut parts: Vec<String> = Vec::new();
            if let Some(t) = time.filter(|s| !s.is_empty()) {
                parts.push(format!("Time: {t}"));
            }
            if let Some(n) = notes.filter(|s| !s.is_empty()) {
                parts.push(n.to_string());
            }
            if parts.is_empty() { None } else { Some(parts.join("\n")) }
        };

        conn.execute(
            "UPDATE events
             SET kind        = ?1,
                 date        = ?2,
                 title       = ?3,
                 location    = ?4,
                 description = ?5,
                 updated_at  = ?6
             WHERE id = ?7",
            rusqlite::params![
                kind,
                date,
                title,
                location.filter(|s| !s.is_empty()),
                description,
                now,
                event_id,
            ],
        )?;

        // Return the refreshed row so the UI can replace its local copy.
        let (account_id, source_msg_id, end_date, status): (i64, String, Option<String>, Option<String>) = conn.query_row(
            "SELECT account_id, source_msg_id, end_date, status FROM events WHERE id = ?1",
            rusqlite::params![event_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;

        Ok(crate::events::Event {
            id: event_id,
            account_id,
            source_msg_id,
            kind: crate::events::EventKind::from_str(kind),
            date: date.to_string(),
            end_date,
            title: title.to_string(),
            location: location.filter(|s| !s.is_empty()).map(str::to_string),
            description,
            status,
        })
    })
}

/// Delete a calendar event by id. Used by the rail's trash button on
/// manual events, plus any future UI that lets the user remove an event
/// entirely (vs. reclassifying).
pub fn delete_event(event_id: i64) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        conn.execute(
            "DELETE FROM events WHERE id = ?1",
            rusqlite::params![event_id],
        )?;
        Ok(())
    })
}

/// Does this account already have an amazon_delivered event in the
/// given Gmail thread? Used by the live delivery-email path to avoid
/// inserting a duplicate delivered row when a prior delivery email or
/// reconciled pending already covers this order. Thread-based, not
/// title-based: two simultaneous orders of the same item (different
/// threads) are independently tracked.
pub fn has_delivered_in_thread(account_id: i64, thread_id: &str) -> anyhow::Result<bool> {
    has_event_in_thread(account_id, "amazon_delivered", thread_id)
}

/// Does this account already have an amazon_delivered event for the
/// given item title within `window_days` of `date` (inclusive)? Used as
/// a last-resort dedupe for a delivery email when its order_id is
/// missing from the existing keeper row's description (legacy manual ✓
/// flips drop the order_id). Narrow window so two real orders of the
/// same SKU placed more than a week apart still track independently.
pub fn has_nearby_delivered_by_title(
    account_id: i64,
    title: &str,
    date: &str,
    window_days: i64,
) -> anyhow::Result<bool> {
    let target = match NaiveDate::parse_from_str(date, "%Y-%m-%d") {
        Ok(d) => d,
        Err(_) => return Ok(false),
    };
    let lo = (target - chrono::Duration::days(window_days))
        .format("%Y-%m-%d")
        .to_string();
    let hi = (target + chrono::Duration::days(window_days))
        .format("%Y-%m-%d")
        .to_string();
    db::with_conn(|conn| {
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM events
             WHERE account_id = ?1
               AND kind = 'amazon_delivered'
               AND LOWER(TRIM(title)) = LOWER(TRIM(?2))
               AND date >= ?3 AND date <= ?4",
            rusqlite::params![account_id, title, lo, hi],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    })
}

/// Pull Amazon's order ID ("114-1234567-1234567") out of an event's
/// description. Amazon uses this ID consistently across the order
/// confirmation, every shipment, and the delivery email, regardless of
/// whether Gmail threads them together -- so it's a more reliable
/// dedupe anchor than thread_id when threading gets weird.
pub fn extract_order_id(description: Option<&str>) -> Option<String> {
    let d = description?;
    let re = regex::Regex::new(r"(\d{3}-\d{7}-\d{7})").ok()?;
    re.captures(d)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
}

/// Does any event for this account with any of the given kinds carry
/// the matching Amazon order ID in its description? Used to suppress
/// duplicate rows from a later Shipped / Delivered email that isn't
/// threaded with its order confirmation by Gmail.
pub fn has_event_with_order_id(
    account_id: i64,
    kinds: &[&str],
    order_id: &str,
) -> anyhow::Result<bool> {
    if kinds.is_empty() {
        return Ok(false);
    }
    db::with_conn(|conn| {
        // Build a parameterised IN() clause -- can't use rarray without a
        // feature flag, so splice the placeholders manually.
        let placeholders = kinds
            .iter()
            .enumerate()
            .map(|(i, _)| format!("?{}", i + 3))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT COUNT(*) FROM events
             WHERE account_id = ?1
               AND description LIKE ?2
               AND kind IN ({placeholders})",
        );
        let like_pattern = format!("%{order_id}%");
        let mut params: Vec<Box<dyn rusqlite::ToSql>> = vec![
            Box::new(account_id),
            Box::new(like_pattern),
        ];
        for k in kinds {
            params.push(Box::new(k.to_string()));
        }
        let refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|b| b.as_ref()).collect();
        let n: i64 = conn.query_row(&sql, refs.as_slice(), |r| r.get(0))?;
        Ok(n > 0)
    })
}

/// Does this account already have an event of `kind` whose source
/// message belongs to the given Gmail thread? Use this for
/// same-order dedupe -- every Amazon shipment / delivery email for a
/// given order threads back to the original order confirmation, so
/// matching thread = same order; different thread = different order.
/// Title-based dedupe is too aggressive (two concurrent orders of the
/// same item share a title).
pub fn has_event_in_thread(
    account_id: i64,
    kind: &str,
    thread_id: &str,
) -> anyhow::Result<bool> {
    db::with_conn(|conn| {
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM events e
             JOIN messages m
               ON m.account_id = e.account_id AND m.id = e.source_msg_id
             WHERE e.account_id = ?1
               AND e.kind       = ?2
               AND m.thread_id  = ?3",
            rusqlite::params![account_id, kind, thread_id],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    })
}

/// Flip an amazon_pending (or amazon_arriving) event to delivered right
/// now, using today's local date as the delivery day. Lets the user say
/// "yes it showed up" from the detail bar without waiting for the Amazon
/// delivery email to arrive (or for cases where Gmail never delivered one).
/// Also sweeps any sibling amazon_arriving rows for the same item so the
/// hollow dot disappears at the same time.
pub fn mark_event_delivered(event_id: i64) -> anyhow::Result<()> {
    use rusqlite::OptionalExtension;
    db::with_conn(|conn| {
        let now = chrono::Utc::now().to_rfc3339();
        let delivery_date = chrono::Local::now().format("%Y-%m-%d").to_string();

        // Pull the event so we know the account + title to sweep siblings,
        // plus the source_msg_id to detect whether a delivered row with
        // the same unique key already exists.
        let (acct_id, title, original_date, existing_desc, source_msg_id): (
            i64,
            String,
            String,
            Option<String>,
            String,
        ) = conn.query_row(
            "SELECT account_id, title, date, description, source_msg_id
             FROM events WHERE id = ?1",
            rusqlite::params![event_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;

        // If a delivered row for this same source message already exists,
        // the UNIQUE(account_id, source_msg_id, kind) index prevents the
        // flip -- just drop this pending row, since the delivered one
        // already covers it.
        let dup: Option<i64> = conn
            .query_row(
                "SELECT id FROM events
                 WHERE account_id = ?1
                   AND source_msg_id = ?2
                   AND kind = 'amazon_delivered'
                   AND id <> ?3
                 LIMIT 1",
                rusqlite::params![acct_id, source_msg_id, event_id],
                |r| r.get(0),
            )
            .optional()?;

        if dup.is_some() {
            conn.execute(
                "DELETE FROM events WHERE id = ?1",
                rusqlite::params![event_id],
            )?;
        } else {
            // Preserve the Category: tag AND the Order ID line from the
            // existing description. Losing the Order ID breaks future
            // dedupe -- when Amazon's real delivery email lands later,
            // the worker can't match by order_id anymore and ends up
            // inserting a second delivered row. Category is kept for
            // display; Order ID is kept for matching.
            let category_line: Option<String> = existing_desc
                .as_deref()
                .and_then(|d| d.lines().find(|l| l.trim_start().starts_with("Category:")))
                .map(|s| s.to_string());
            let order_id: Option<String> = extract_order_id(existing_desc.as_deref());
            let mut new_desc = format!(
                "Ordered on {original_date} · Delivered on {delivery_date}"
            );
            if let Some(oid) = order_id {
                new_desc.push('\n');
                new_desc.push_str("Order ");
                new_desc.push_str(&oid);
            }
            if let Some(cat) = category_line {
                new_desc.push('\n');
                new_desc.push_str(&cat);
            }

            conn.execute(
                "UPDATE events
                 SET kind        = 'amazon_delivered',
                     description = ?1,
                     status      = 'delivered',
                     updated_at  = ?2
                 WHERE id = ?3",
                rusqlite::params![new_desc, now, event_id],
            )?;
        }

        // Sweep any arriving estimate for the same item regardless of
        // which branch we took above.
        conn.execute(
            "DELETE FROM events
             WHERE account_id = ?1
               AND kind = 'amazon_arriving'
               AND LOWER(TRIM(title)) = LOWER(TRIM(?2))",
            rusqlite::params![acct_id, title],
        )?;

        Ok(())
    })
}

/// Empty the "other" label of anything older than 24 h. Called every poll
/// cycle; idempotent. Covers newsletters that have been sitting around.
/// Skips label_locked rows -- if the user explicitly dropped something
/// into Other, don't silently delete it. (Their deletes still land here
/// via the bulk Delete button, which also sets label_locked = 1.)
pub fn purge_stale_other() -> anyhow::Result<u32> {
    db::with_conn(|conn| {
        let cutoff = (chrono::Utc::now() - chrono::Duration::days(1)).to_rfc3339();
        let n = conn.execute(
            "DELETE FROM messages
             WHERE label = 'other'
               AND received_at < ?1
               AND label_locked = 0",
            rusqlite::params![cutoff],
        )?;
        Ok(n as u32)
    })
}

/// Manually move a message to a different label. Used by the drag-and-drop
/// reclassifier, the bulk Seen/Handled/Revert actions, and the per-row
/// Mark Handled / Revert pills. Sets label_locked=1 so the next Gmail
/// poll won't revert the user's decision via the upsert ON CONFLICT.
pub fn reclassify_message(account_id: i64, msg_id: &str, label: &str) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        conn.execute(
            "UPDATE messages
             SET label = ?1, label_locked = 1
             WHERE account_id = ?2 AND id = ?3",
            rusqlite::params![label, account_id, msg_id],
        )?;
        Ok(())
    })
}

/// Overwrite a message's cached classifier output. The `tldr` column is
/// always updated. The `label` column is only updated if the user
/// hasn't locked it via a manual drag; the locked state carries the
/// user's intent. `importance` follows the same lock. `body_plain` is
/// refreshed so the UI detail pane matches what the latest classifier
/// saw.
pub fn update_message_tldr(
    account_id: i64,
    msg_id: &str,
    tldr: Option<&str>,
    label: &str,
    importance: i64,
    body_plain: Option<&str>,
) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        conn.execute(
            "UPDATE messages
             SET tldr       = ?1,
                 body_plain = COALESCE(?2, body_plain),
                 label      = CASE WHEN label_locked = 1
                                   THEN label ELSE ?3 END,
                 importance = CASE WHEN label_locked = 1
                                   THEN importance ELSE ?4 END
             WHERE account_id = ?5 AND id = ?6",
            rusqlite::params![tldr, body_plain, label, importance, account_id, msg_id],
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
        "SELECT id, account_id, subject, from_addr, snippet, body_plain, tldr,
                label, received_at, seen_at IS NOT NULL AS seen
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
                    body_plain: row.get(5)?,
                    tldr: row.get(6)?,
                    label: row.get(7)?,
                    received_at: row.get(8)?,
                    seen: row.get::<_, i64>(9)? != 0,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_order_id_from_order_line() {
        assert_eq!(
            extract_order_id(Some("Order 114-1234567-1234567\nCategory: item")),
            Some("114-1234567-1234567".into()),
        );
    }

    #[test]
    fn extract_order_id_from_mixed_description() {
        assert_eq!(
            extract_order_id(Some(
                "Ordered on 2026-04-16 · Delivered on 2026-04-17\nOrder 112-0299002-0796253\nCategory: tampon box",
            )),
            Some("112-0299002-0796253".into()),
        );
    }

    #[test]
    fn extract_order_id_from_raw_digits() {
        // No "Order" prefix -- our regex finds the 3-7-7 digit pattern anywhere.
        assert_eq!(
            extract_order_id(Some("Your order number is 114-9999999-9999999 for item X")),
            Some("114-9999999-9999999".into()),
        );
    }

    #[test]
    fn extract_order_id_returns_none_for_unrelated_digits() {
        // Two 7-digit groups separated by a dash is the shape; random
        // shorter digit strings must not match.
        assert_eq!(
            extract_order_id(Some("Invoice #1234 for $42.00")),
            None,
        );
    }

    #[test]
    fn extract_order_id_returns_none_for_empty() {
        assert_eq!(extract_order_id(None), None);
        assert_eq!(extract_order_id(Some("")), None);
    }

    #[test]
    fn extract_order_id_first_match_wins() {
        // If two order IDs appear, caller gets the first one.
        assert_eq!(
            extract_order_id(Some(
                "Order 114-1111111-1111111 then 114-2222222-2222222",
            )),
            Some("114-1111111-1111111".into()),
        );
    }
}

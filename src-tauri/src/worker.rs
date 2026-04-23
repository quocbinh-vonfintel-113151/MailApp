//! Background polling loop. Every POLL_INTERVAL for each linked account:
//!   1. Bootstrap `historyId` from `users.getProfile` if this is the account's
//!      first poll; skip past mail so polling starts "from now".
//!   2. `users.history.list` → IDs of messages added since last poll.
//!   3. Also queue any message currently labeled `pending` so it gets another
//!      shot at Ollama.
//!   4. For each ID: `messages.get` → classify (rules first, LLM fallback,
//!      `Pending` on LLM failure) → extract events (Amazon parser + LLM) →
//!      upsert.
//!   5. Persist the new `historyId` + `last_synced_at`.
//!   6. Emit one grouped toast per actionable label.

use std::collections::HashSet;
use std::time::Duration;
use tauri::{async_runtime, AppHandle};
use tokio::time::interval;

use crate::accounts::{self, Account};
use crate::classify::{self, llm::OllamaSummarizer, Classification, Label};
use crate::events::extract::ExtractedEvent;
use crate::events::llm::OllamaEventExtractor;
use crate::gmail::client::{GmailClient, RawMessage};
use crate::notify::CycleDelta;
use crate::store::db;
use rusqlite::OptionalExtension;

const POLL_INTERVAL: Duration = Duration::from_secs(20);

pub fn spawn(app: AppHandle) {
    // One-shot migrations: catch up rows written before their current
    // parsing path landed.
    if let Ok(n) = crate::store::backfill_amazon_event_titles() {
        if n > 0 {
            tracing::info!(updated = n, "backfilled legacy Amazon event titles");
        }
    }
    if let Ok(n) = crate::store::reconcile_delivered_pending_pairs() {
        if n > 0 {
            tracing::info!(
                updated = n,
                "reconciled legacy Amazon pending/delivered pairs"
            );
        }
    }

    // Async migration: fill Category: lines onto Amazon events stored
    // before the product-category LLM call was introduced. Runs once per
    // launch inside the worker's async runtime so we can await Ollama.
    let backfill_app = app.clone();
    async_runtime::spawn(async move {
        if let Err(e) = backfill_amazon_categories(&backfill_app).await {
            tracing::warn!(error = %e, "backfill_amazon_categories failed");
        }
    });

    // Tauri's setup() hook runs before the app's tokio runtime is
    // current on this thread, so plain tokio::spawn would panic with
    // "no reactor running". async_runtime::spawn binds to Tauri's
    // runtime and keeps tokio primitives (interval, sleep, reqwest)
    // working inside the spawned task.
    async_runtime::spawn(async move {
        // tokio's interval fires immediately on the first tick, so the
        // first poll happens right after the app finishes setup rather
        // than one POLL_INTERVAL later.
        let mut ticker = interval(POLL_INTERVAL);
        loop {
            ticker.tick().await;
            if let Err(e) = run_cycle(&app).await {
                tracing::warn!(error = %e, "poll cycle failed");
            }
        }
    });
}

/// Walk every Amazon calendar event whose description doesn't yet carry a
/// "Category: ..." line and ask Ollama for a short casual category, then
/// append it. One LLM call per stale event, cached by the lowercased title
/// so the same item isn't queried twice in the same pass.
async fn backfill_amazon_categories(_app: &AppHandle) -> anyhow::Result<()> {
    use std::collections::HashMap;

    #[derive(Debug)]
    struct Row {
        id: i64,
        title: String,
        description: Option<String>,
    }

    let stale: Vec<Row> = crate::store::db::with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, title, description FROM events
             WHERE kind LIKE 'amazon_%'
               AND (description IS NULL OR description NOT LIKE '%Category:%')",
        )?;
        let rows: Vec<Row> = stmt
            .query_map([], |r| {
                Ok(Row {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    description: r.get(2)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    })?;

    if stale.is_empty() {
        return Ok(());
    }

    let summarizer = OllamaSummarizer::default();
    let mut cache: HashMap<String, String> = HashMap::new();
    let mut updated: u32 = 0;

    for row in stale {
        let key = row.title.trim().to_lowercase();
        let cat = if let Some(c) = cache.get(&key) {
            c.clone()
        } else {
            match summarizer.product_category(&row.title).await {
                Ok(Some(c)) => {
                    cache.insert(key.clone(), c.clone());
                    c
                }
                _ => continue,
            }
        };
        let new_desc = match row.description {
            Some(ref d) if !d.is_empty() => format!("{d}\nCategory: {cat}"),
            _ => format!("Category: {cat}"),
        };
        crate::store::db::with_conn(|conn| {
            conn.execute(
                "UPDATE events SET description = ?1, updated_at = ?2 WHERE id = ?3",
                rusqlite::params![new_desc, chrono::Utc::now().to_rfc3339(), row.id],
            )?;
            Ok(())
        })?;
        updated += 1;
    }

    if updated > 0 {
        tracing::info!(updated, "backfilled Amazon product categories");
    }
    Ok(())
}

/// Manually trigger a single poll cycle (wired to the "Sync now" button).
pub async fn trigger_cycle(app: AppHandle) -> anyhow::Result<()> {
    run_cycle(&app).await
}

/// One-off backfill: for each linked account, fetch the most recent `limit`
/// messages via users.messages.list and run them through the normal
/// Re-fetch a single message from Gmail and re-run the classifier, then
/// overwrite its cached `tldr` (always) and `label` (only if the user
/// hasn't manually reclassified it). Used by the UI "Refresh TL;DR"
/// action on the email detail card so the user can pick up prompt /
/// code changes without waiting for a full resync.
pub async fn regenerate_tldr(account_id: i64, msg_id: &str) -> anyhow::Result<String> {
    let acct = accounts::list()?
        .into_iter()
        .find(|a| a.id == account_id)
        .ok_or_else(|| anyhow::anyhow!("account {account_id} not found"))?;
    let client = GmailClient::new(acct.clone());
    let raw = client.get_message(msg_id).await?;
    let summarizer = OllamaSummarizer::default();
    let classification = classify::classify_message(&raw, &summarizer).await?;
    let new_tldr = classification.tldr.clone().unwrap_or_default();

    crate::store::update_message_tldr(
        account_id,
        msg_id,
        classification.tldr.as_deref(),
        classification.label.as_str(),
        classification.importance as i64,
        // Also refresh body_plain: the latest classifier pulls via
        // effective_body(), so storing the raw body_plain keeps the UI
        // detail pane in sync with what the model saw.
        if raw.body_plain.is_empty() {
            None
        } else {
            Some(raw.body_plain.as_str())
        },
    )?;
    Ok(new_tldr)
}

/// classify + extract + persist pipeline. Used to seed the DB with recent
/// history without waiting for live polling.
pub async fn backfill_recent(app: AppHandle, limit: u32) -> anyhow::Result<u32> {
    let accounts = accounts::list()?;
    let summarizer = OllamaSummarizer::default();
    let extractor = OllamaEventExtractor::default();
    let mut processed: u32 = 0;
    let mut delta = CycleDelta::default();

    for acct in accounts {
        let client = GmailClient::new(acct.clone());
        let ids = match client.messages_list("", limit).await {
            Ok(ids) => ids,
            Err(e) => {
                tracing::warn!(
                    account = %acct.email,
                    error = %e,
                    "backfill messages_list failed"
                );
                continue;
            }
        };
        for msg_id in ids {
            if let Err(e) =
                process_message(&client, &acct, &msg_id, &summarizer, &extractor, &mut delta).await
            {
                tracing::warn!(msg_id = %msg_id, error = %e, "backfill process_message failed");
                continue;
            }
            processed += 1;
        }
    }

    if let Err(e) = crate::notify::emit_grouped(&app, &delta) {
        tracing::warn!(error = %e, "backfill toast emit failed");
    }
    Ok(processed)
}

async fn run_cycle(app: &AppHandle) -> anyhow::Result<()> {
    // Cheap daily-rotation step: delete anything in "other" older than
    // 24 h. Runs every cycle, which is fine -- it only touches rows
    // that are already stale so the work plateaus at zero quickly.
    if let Ok(n) = crate::store::purge_stale_other() {
        if n > 0 {
            tracing::info!(deleted = n, "purged stale 'other' messages");
        }
    }

    let accounts = accounts::list()?;
    let summarizer = OllamaSummarizer::default();
    let extractor = OllamaEventExtractor::default();

    for acct in accounts {
        tracing::debug!(email = %acct.email, "polling account");
        let mut delta = CycleDelta::default();
        if let Err(e) = sync_account(&acct, &summarizer, &extractor, &mut delta).await {
            tracing::warn!(account = %acct.email, error = %e, "account sync failed");
        }
        if let Err(e) = crate::notify::emit_grouped(app, &delta) {
            tracing::warn!(error = %e, "toast emit failed");
        }
    }
    Ok(())
}

async fn sync_account(
    acct: &Account,
    summarizer: &OllamaSummarizer,
    extractor: &OllamaEventExtractor,
    delta: &mut CycleDelta,
) -> anyhow::Result<()> {
    let client = GmailClient::new(acct.clone());

    // First poll for this account: seed a historyId and skip backfill so
    // the user doesn't get a flood of toasts for old mail on link.
    let history_id = match acct.history_id.as_deref() {
        Some(h) => h.to_string(),
        None => {
            let profile = client.get_profile().await?;
            save_history_id(acct.id, &profile.history_id)?;
            save_last_synced(acct.id)?;
            return Ok(());
        }
    };

    // Gmail expires history entries after ~7 days. If the request fails,
    // re-seed so the next cycle starts clean rather than looping errors.
    let (new_ids, latest_history_id) = match client.history_list(&history_id).await {
        Ok(t) => t,
        Err(e) => {
            tracing::warn!(error = %e, "history.list failed; re-seeding historyId");
            let profile = client.get_profile().await?;
            save_history_id(acct.id, &profile.history_id)?;
            save_last_synced(acct.id)?;
            return Ok(());
        }
    };

    let pending_ids = load_pending_message_ids(acct.id)?;
    let to_process = dedup(new_ids, pending_ids);

    for msg_id in to_process {
        if let Err(e) =
            process_message(&client, acct, &msg_id, summarizer, extractor, delta).await
        {
            tracing::warn!(msg_id = %msg_id, error = %e, "message process failed");
        }
    }

    save_history_id(acct.id, &latest_history_id)?;
    save_last_synced(acct.id)?;
    Ok(())
}

async fn process_message(
    client: &GmailClient,
    acct: &Account,
    msg_id: &str,
    summarizer: &OllamaSummarizer,
    extractor: &OllamaEventExtractor,
    delta: &mut CycleDelta,
) -> anyhow::Result<()> {
    let raw = client.get_message(msg_id).await?;

    // Skip drafts (user's unfinished composition) and outgoing-only mail
    // (SENT but not INBOX). This is an inbox assistant -- the user's own
    // Sent copies and drafts aren't classifier input. The Inbox-label copy
    // on the receiving account still flows through normally.
    // Also skip anything Gmail flagged SPAM or TRASH: we want nothing to
    // do with those; don't classify, don't notify, don't store.
    let is_draft = raw.label_ids.iter().any(|l| l == "DRAFT");
    let has_sent = raw.label_ids.iter().any(|l| l == "SENT");
    let has_inbox = raw.label_ids.iter().any(|l| l == "INBOX");
    let is_spam_or_trash = raw
        .label_ids
        .iter()
        .any(|l| l == "SPAM" || l == "TRASH");
    if is_draft || (has_sent && !has_inbox) || is_spam_or_trash {
        tracing::debug!(
            msg_id = %raw.id,
            labels = ?raw.label_ids,
            "skipping draft/outgoing/spam message"
        );
        return Ok(());
    }

    let mut classification = match classify::classify_message(&raw, summarizer).await {
        Ok(c) => c,
        Err(e) => {
            tracing::info!(
                from = %raw.from,
                subject = %raw.subject,
                error = %e,
                "classification deferred to Pending"
            );
            Classification {
                label: Label::Pending,
                tldr: None,
                importance: 50,
            }
        }
    };

    // Rules-classified messages carry no TL;DR; backfill one via the LLM
    // for every label. Amazon orders and newsletters live in Other but
    // still benefit from a "you ordered X / weekly digest of Y" summary
    // instead of the raw Gmail snippet. If the LLM call fails (e.g.
    // Ollama down), the UI falls back to the Gmail snippet.
    if classification.tldr.is_none() {
        match summarizer.summarize(&raw).await {
            Ok(Some(s)) => classification.tldr = Some(s),
            Ok(None) => {}
            Err(e) => {
                tracing::info!(msg_id = %raw.id, error = %e, "summarize skipped");
            }
        }
    }

    let extracted = match crate::events::extract::extract_events(&raw, extractor).await {
        Ok(v) => v,
        Err(e) => {
            tracing::info!(msg_id = %raw.id, error = %e, "event extraction skipped");
            vec![]
        }
    };

    let prev_label = prev_message_label(acct.id, &raw.id)?;
    upsert_message(acct.id, &raw, &classification)?;

    for mut ev in extracted {
        // Enrich Amazon events with a friendly product category so the
        // calendar's compact detail can render "SKU name - ginseng" etc.
        // The category is appended to the description as "Category: …" so
        // it survives a DB round-trip without a schema change.
        if ev.kind.starts_with("amazon_") && !ev.description
            .as_deref()
            .map(|d| d.contains("Category:"))
            .unwrap_or(false)
        {
            if let Ok(Some(cat)) = summarizer.product_category(&ev.title).await {
                let base = ev.description.take().unwrap_or_default();
                ev.description = Some(if base.is_empty() {
                    format!("Category: {cat}")
                } else {
                    format!("{base}\nCategory: {cat}")
                });
            }
        }
        // Amazon delivery message: replace the earlier amazon_pending event
        // from the same thread rather than dropping a duplicate row on the
        // calendar.
        if ev.kind == "amazon_delivered" {
            if let Ok(true) = crate::store::upgrade_amazon_pending_in_thread(
                acct.id,
                &raw.thread_id,
                &raw.id,
                &ev,
            ) {
                delta.calendar_events += 1;
                continue;
            }
            // Upgrade found no pending to flip. Before inserting a
            // standalone delivered, check four dedupe anchors in
            // order of reliability:
            //   1. Amazon order ID (stable across order confirmation,
            //      shipment, and delivery; survives thread splits and
            //      manual ✓ flips).
            //   2. Thread id (catches order -> delivery in same thread).
            //   3. Title + 7-day window -- final fallback for legacy
            //      delivered rows whose description lost the order_id
            //      (e.g. pre-fix manual ✓ flips). Two genuine orders
            //      of the same SKU are nearly always 7+ days apart, so
            //      the narrow window doesn't collapse real distinct
            //      orders.
            let ev_order_id = crate::store::extract_order_id(ev.description.as_deref());
            if let Some(oid) = ev_order_id.as_deref() {
                if crate::store::has_event_with_order_id(
                    acct.id,
                    &["amazon_delivered"],
                    oid,
                )? {
                    continue;
                }
            }
            if crate::store::has_delivered_in_thread(acct.id, &raw.thread_id)? {
                continue;
            }
            if crate::store::has_nearby_delivered_by_title(
                acct.id,
                &ev.title,
                &ev.date,
                7,
            )? {
                continue;
            }
        }
        // Dedupe for amazon_pending / amazon_arriving. Key insight:
        // pending and arriving are COMPLEMENTARY events for the same
        // order (pending = filled dot on order day; arriving = hollow
        // dot on ETA day). So a pending row with order_id X should
        // NOT block an incoming arriving row for that same order_id.
        //
        // Rules:
        //   amazon_pending  -> block if pending or delivered with same
        //                      order_id already exists (same order, we
        //                      already have its primary row).
        //   amazon_arriving -> block if arriving or delivered with same
        //                      order_id already exists (same order's ETA
        //                      is already tracked, or it's already
        //                      delivered).
        // Order confirmations that carry arriving info push both events
        // at once; the pending goes in first, then the arriving isn't
        // blocked because the only rows sharing its order_id are pending
        // (ignored for arriving's dedupe check).
        if ev.kind == "amazon_pending" || ev.kind == "amazon_arriving" {
            let ev_order_id = crate::store::extract_order_id(ev.description.as_deref());
            let relevant_kinds: &[&str] = match ev.kind.as_str() {
                "amazon_pending" => &["amazon_pending", "amazon_delivered"],
                "amazon_arriving" => &["amazon_arriving", "amazon_delivered"],
                _ => &[],
            };
            let already_present = if let Some(oid) = ev_order_id.as_deref() {
                crate::store::has_event_with_order_id(acct.id, relevant_kinds, oid)?
            } else {
                // No order_id -- thread-based fallback. Still scoped to
                // the same kind so we don't cross-block complementary
                // events that share a thread.
                crate::store::has_delivered_in_thread(acct.id, &raw.thread_id)?
                    || crate::store::has_event_in_thread(
                        acct.id,
                        &ev.kind,
                        &raw.thread_id,
                    )?
            };
            if already_present {
                continue;
            }
        }
        if upsert_event(acct.id, &raw.id, &ev)? {
            delta.calendar_events += 1;
        }
    }

    // Count only when the message is new OR changes label, so Pending
    // retries that resolve (e.g. Pending → Respond) count once — and
    // Pending ↻ Pending stays silent.
    let label_str = classification.label.as_str().to_string();
    if prev_label.as_deref() != Some(label_str.as_str()) {
        *delta.per_label.entry(label_str.clone()).or_default() += 1;
        // When a message freshly enters the "respond" bucket, fire a
        // per-message ntfy push carrying its TL;DR as the body. The
        // desktop toast still aggregates at end-of-cycle via
        // emit_grouped; the push is the phone-actionable version.
        if label_str == "respond" {
            let body = classification
                .tldr
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| raw.subject.clone());
            crate::notify::try_push("MailApp", &body);
        }
    }
    Ok(())
}

fn dedup(a: Vec<String>, b: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(a.len() + b.len());
    for id in a.into_iter().chain(b) {
        if seen.insert(id.clone()) {
            out.push(id);
        }
    }
    out
}

fn save_history_id(account_id: i64, history_id: &str) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        conn.execute(
            "UPDATE accounts SET history_id = ?1 WHERE id = ?2",
            rusqlite::params![history_id, account_id],
        )?;
        Ok(())
    })
}

fn save_last_synced(account_id: i64) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "UPDATE accounts SET last_synced_at = ?1 WHERE id = ?2",
            rusqlite::params![now, account_id],
        )?;
        Ok(())
    })
}

fn load_pending_message_ids(account_id: i64) -> anyhow::Result<Vec<String>> {
    db::with_conn(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id FROM messages WHERE account_id = ?1 AND label = 'pending'",
        )?;
        let ids = stmt
            .query_map([account_id], |row| row.get::<_, String>(0))?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(ids)
    })
}

fn prev_message_label(account_id: i64, msg_id: &str) -> anyhow::Result<Option<String>> {
    db::with_conn(|conn| {
        Ok(conn
            .query_row(
                "SELECT label FROM messages WHERE account_id = ?1 AND id = ?2",
                rusqlite::params![account_id, msg_id],
                |row| row.get::<_, String>(0),
            )
            .optional()?)
    })
}

fn upsert_message(
    account_id: i64,
    raw: &RawMessage,
    c: &Classification,
) -> anyhow::Result<()> {
    db::with_conn(|conn| {
        conn.execute(
            // ON CONFLICT: update everything EXCEPT label/tldr/importance
            // when the user has locked the label (manual reclassify).
            // Otherwise treat the fresh classifier output as ground truth.
            // Also freeze the received_at -- Gmail occasionally ticks it.
            "INSERT INTO messages
               (id, account_id, thread_id, subject, from_addr, snippet,
                body_plain, tldr, label, importance, received_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(account_id, id) DO UPDATE SET
               thread_id   = excluded.thread_id,
               subject     = excluded.subject,
               from_addr   = excluded.from_addr,
               snippet     = excluded.snippet,
               body_plain  = excluded.body_plain,
               tldr        = CASE WHEN messages.label_locked = 1
                                  THEN messages.tldr
                                  ELSE excluded.tldr END,
               label       = CASE WHEN messages.label_locked = 1
                                  THEN messages.label
                                  ELSE excluded.label END,
               importance  = CASE WHEN messages.label_locked = 1
                                  THEN messages.importance
                                  ELSE excluded.importance END,
               received_at = excluded.received_at",
            rusqlite::params![
                raw.id,
                account_id,
                raw.thread_id,
                raw.subject,
                raw.from,
                raw.snippet,
                // Store None rather than "" when the message has no
                // plain-text alternative (HTML-only mail) -- the UI can
                // then fall back to the snippet cleanly.
                if raw.body_plain.is_empty() { None } else { Some(&raw.body_plain) },
                c.tldr,
                c.label.as_str(),
                c.importance as i64,
                raw.received_at,
            ],
        )?;
        Ok(())
    })
}

/// Returns `true` when the event row is newly inserted (not a rerun of the
/// same `(account, msg, kind)` triple). Drives the calendar toast count.
fn upsert_event(
    account_id: i64,
    source_msg_id: &str,
    ev: &ExtractedEvent,
) -> anyhow::Result<bool> {
    db::with_conn(|conn| {
        let existed: Option<bool> = conn
            .query_row(
                "SELECT 1 FROM events
                 WHERE account_id = ?1 AND source_msg_id = ?2 AND kind = ?3",
                rusqlite::params![account_id, source_msg_id, ev.kind],
                |_| Ok(true),
            )
            .optional()?;
        let now = chrono::Utc::now().to_rfc3339();
        conn.execute(
            "INSERT INTO events
               (account_id, source_msg_id, kind, date, end_date, title,
                location, description, status, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)
             ON CONFLICT(account_id, source_msg_id, kind) DO UPDATE SET
               date        = excluded.date,
               end_date    = excluded.end_date,
               title       = excluded.title,
               location    = excluded.location,
               description = excluded.description,
               status      = excluded.status,
               updated_at  = excluded.updated_at",
            rusqlite::params![
                account_id,
                source_msg_id,
                ev.kind,
                ev.date,
                ev.end_date,
                ev.title,
                ev.location,
                ev.description,
                ev.status,
                now,
            ],
        )?;
        Ok(existed.is_none())
    })
}

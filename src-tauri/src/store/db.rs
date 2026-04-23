//! SQLite connection + schema. The release build enables the
//! `encrypted-db` feature to use SQLCipher; see `Cargo.toml`.

use once_cell::sync::OnceCell;
use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

static CONN: OnceCell<Mutex<Connection>> = OnceCell::new();

pub fn init(app: &AppHandle) -> anyhow::Result<()> {
    let dir: PathBuf = app
        .path()
        .app_data_dir()
        .map_err(|e| anyhow::anyhow!("no app_data_dir: {e}"))?;
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("mailapp.db");
    let conn = Connection::open(path)?;
    apply_migrations(&conn)?;
    CONN.set(Mutex::new(conn))
        .map_err(|_| anyhow::anyhow!("db already initialised"))?;
    Ok(())
}

pub fn with_conn<T, F>(f: F) -> anyhow::Result<T>
where
    F: FnOnce(&Connection) -> anyhow::Result<T>,
{
    let lock = CONN
        .get()
        .ok_or_else(|| anyhow::anyhow!("db not initialised"))?;
    let guard = lock
        .lock()
        .map_err(|_| anyhow::anyhow!("db mutex poisoned"))?;
    f(&guard)
}

fn apply_migrations(conn: &Connection) -> anyhow::Result<()> {
    // Additive migration for per-message seen state. Swallow the
    // "duplicate column" error on subsequent runs -- SQLite doesn't
    // support IF NOT EXISTS on ALTER TABLE.
    let _ = conn.execute("ALTER TABLE messages ADD COLUMN seen_at TEXT", []);

    // Additive migration: label_locked flag. Set to 1 when the user
    // manually reclassifies a message (drag-drop, bulk action, per-row
    // button). The worker's upsert respects the lock and refuses to
    // overwrite the label / tldr on subsequent polls. Swallow the
    // "duplicate column" error on repeat startup.
    let _ = conn.execute(
        "ALTER TABLE messages ADD COLUMN label_locked INTEGER NOT NULL DEFAULT 0",
        [],
    );

    // Generic key/value settings table. Used for user-visible toggles
    // (push notification topic, etc.). Keeps user prefs out of the
    // messages/events tables so they aren't touched by polling.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS settings (
           key   TEXT PRIMARY KEY,
           value TEXT NOT NULL
         );",
    )?;

    // Additive migration: store the full plain-text body so the email
    // detail pane can render more than Gmail's ~200-char snippet.
    // Populated on ingest in worker.rs::upsert_message. Swallow the
    // "duplicate column" error on repeat startup.
    let _ = conn.execute("ALTER TABLE messages ADD COLUMN body_plain TEXT", []);

    // One-time cleanup: earlier worker revisions didn't filter drafts or
    // outgoing-only mail, which surfaces as empty-subject rows from the
    // user's own address. Drop them; future fetches filter on labelIds.
    let _ = conn.execute(
        "DELETE FROM messages WHERE subject IS NULL OR subject = ''",
        [],
    );

    // One-time: if an earlier session ran in WAL mode, fold any pending
    // WAL entries back into the main DB and drop the WAL/SHM files before
    // switching modes. Otherwise SQLite refuses the mode change with
    // SQLITE_BUSY while WAL is active.
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");

    conn.execute_batch(
        r#"
        /* DELETE (rollback) journal mode is less performant than WAL but
           durable under forced process kill: committed transactions are
           in the main DB before fsync returns, so there's no WAL file to
           lose. Our write volume is trivial, so we can afford it. */
        PRAGMA journal_mode=DELETE;
        PRAGMA synchronous=FULL;
        PRAGMA foreign_keys=ON;

        CREATE TABLE IF NOT EXISTS accounts (
          id             INTEGER PRIMARY KEY AUTOINCREMENT,
          email          TEXT NOT NULL UNIQUE,
          display_name   TEXT,
          history_id     TEXT,
          added_at       TEXT NOT NULL,
          last_synced_at TEXT
        );

        CREATE TABLE IF NOT EXISTS messages (
          id           TEXT NOT NULL,
          account_id   INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
          thread_id    TEXT,
          subject      TEXT,
          from_addr    TEXT,
          snippet      TEXT,
          tldr         TEXT,
          label        TEXT NOT NULL,
          importance   INTEGER NOT NULL DEFAULT 0,
          received_at  TEXT NOT NULL,
          raw_path     TEXT,
          PRIMARY KEY (account_id, id)
        );
        CREATE INDEX IF NOT EXISTS idx_messages_label
          ON messages(account_id, label, received_at DESC);

        CREATE TABLE IF NOT EXISTS events (
          id            INTEGER PRIMARY KEY AUTOINCREMENT,
          account_id    INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
          source_msg_id TEXT NOT NULL,
          kind          TEXT NOT NULL,
          date          TEXT NOT NULL,
          end_date      TEXT,
          title         TEXT NOT NULL,
          location      TEXT,
          description   TEXT,
          status        TEXT,
          created_at    TEXT NOT NULL,
          updated_at    TEXT NOT NULL,
          UNIQUE(account_id, source_msg_id, kind)
        );
        CREATE INDEX IF NOT EXISTS idx_events_date
          ON events(account_id, date);

        CREATE TABLE IF NOT EXISTS archive_items (
          id           INTEGER PRIMARY KEY AUTOINCREMENT,
          account_id   INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
          msg_id       TEXT NOT NULL,
          filename     TEXT NOT NULL,
          disk_path    TEXT NOT NULL,
          saved_at     TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS tab_state (
          label   TEXT PRIMARY KEY,
          seen_at TEXT NOT NULL
        );
        "#,
    )?;
    Ok(())
}

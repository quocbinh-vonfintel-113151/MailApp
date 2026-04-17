# MailApp — Local Gmail Assistant

A lightweight Windows desktop assistant that reads your Gmail, sorts messages
into labelled tabs, summarises important ones with a **local** LLM, and
extracts date-bound events (tickets, Amazon orders) onto a built-in calendar.

No email content ever leaves your machine.

## Tabs

- **Important matters** — Bank notices, legal docs, landlord messages, etc.
- **Amazon orders** — Shipment + delivery tracking, also fed to Calendar.
- **Calendar** — Month grid with event chips (tickets, orders, appointments)
  and a right-side legend + detail panel.
- **Archive** — Auto-saved PDFs of high-importance documents (lease, tax…).
- **Junk** — Newsletters, marketing, bulk mail. Silent (no toasts).
- **Everything else** — Residual inbox.
- **Settings** — Add/remove Gmail accounts, polling interval, rules.

Multi-account: link any number of Gmail accounts. The sidebar switcher scopes
every tab to a single account or "All accounts".

## Architecture

- **Tauri 2.x** (Rust backend + webview frontend)
- **React + TypeScript + Vite** UI
- **SQLite (+ SQLCipher for Windows release builds)** for local cache
- **Windows Credential Manager** via the `keyring` crate for OAuth tokens
- **Ollama** (`http://127.0.0.1:11434`) for local LLM summarisation and event
  extraction — pluggable behind a `Summarizer` / `EventExtractor` trait

See `/root/.claude/plans/how-safe-would-this-whimsical-quasar.md` for the
full design doc.

## Dev setup

Requirements: Rust (1.78+), Node 20+, Ollama with a model pulled
(`ollama pull llama3.1:8b-instruct-q4_K_M` recommended).

```bash
npm install
npm run tauri dev
```

## Status

**Scaffold only.** OAuth, Gmail fetch, classification, event extraction, and
the calendar UI are stubbed with the right module boundaries but not yet
wired up end-to-end.

# MailApp — Local Gmail Assistant

A lightweight Windows desktop assistant that reads your Gmail, sorts messages
into labelled tabs, summarises important ones with a **local** LLM, and
extracts date-bound events (tickets, Amazon orders) onto a built-in calendar.

No email content ever leaves your machine.

## Tabs

- **Should respond** — Messages that need a reply or action: unpaid
  invoices, questions, recruiter outreach, scheduling.
- **Calendar** — Month grid with event chips (tickets, Amazon orders,
  appointments, bill due dates) + legend + detail panel.
- **Important** — Important but informational: security alerts, policy
  updates, legal notices, lease communications.
- **Archive** — Past-tense transaction records: paid invoices, order
  confirmations, receipts, shipping notifications for delivered orders.
- **Pending** — Messages the rules classifier couldn't decide when Ollama
  was unreachable. The worker retries these on every poll cycle.
- **Everything else** — Newsletters, promotional mail, bulk mail, Amazon
  transactional (its value is already in the Calendar), and residual inbox.

A gear icon at the bottom of the sidebar opens Settings (add/remove Gmail
accounts). Toasts fire only for **Should respond**, **Important**, and
**Calendar** — the other buckets are silent.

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

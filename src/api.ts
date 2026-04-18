import { invoke } from "@tauri-apps/api/core";
import {
  enable as enableAutostart,
  disable as disableAutostart,
  isEnabled as isAutostartEnabled,
} from "@tauri-apps/plugin-autostart";

export type Account = {
  id: number;
  email: string;
  display_name: string | null;
  history_id: string | null;
  added_at: string;
  last_synced_at: string | null;
};

export type AccountScope =
  | { kind: "all" }
  | { kind: "one"; value: number };

export type MessageSummary = {
  id: string;
  account_id: number;
  subject: string;
  from: string;
  snippet: string;
  tldr: string | null;
  label: string;
  received_at: string;
  seen: boolean;
};

export type EventKind =
  | "ticket"
  | "amazon_pending"
  | "amazon_arriving"
  | "amazon_delivered"
  | "appointment"
  | "bill_due"
  | "other";

export type CalendarEvent = {
  id: number;
  account_id: number;
  source_msg_id: string;
  kind: EventKind;
  date: string;
  end_date: string | null;
  title: string;
  location: string | null;
  description: string | null;
  status: string | null;
};

export const api = {
  listAccounts: () => invoke<Account[]>("list_accounts"),
  listMessages: (scope: AccountScope, label: string) =>
    invoke<MessageSummary[]>("list_messages", { accountScope: scope, label }),
  listEvents: (scope: AccountScope, year: number, month: number) =>
    invoke<CalendarEvent[]>("list_events", { accountScope: scope, year, month }),
  startOAuth: () => invoke<Account>("start_oauth"),
  removeAccount: (email: string) => invoke<void>("remove_account", { email }),
  syncNow: () => invoke<void>("sync_now"),
  backfillRecent: (limit: number) => invoke<number>("backfill_recent", { limit }),
  unreadCounts: () => invoke<Record<string, number>>("unread_counts"),
  markTabSeen: (label: string) => invoke<void>("mark_tab_seen", { label }),
  markMessageSeen: (accountId: number, msgId: string) =>
    invoke<void>("mark_message_seen", { accountId, msgId }),
  markMessageUnseen: (accountId: number, msgId: string) =>
    invoke<void>("mark_message_unseen", { accountId, msgId }),
  reclassifyMessage: (accountId: number, msgId: string, label: string) =>
    invoke<void>("reclassify_message", { accountId, msgId, label }),
  setUnreadIndicator: (count: number) =>
    invoke<void>("set_unread_indicator", { count }),
  isAutostartEnabled,
  enableAutostart,
  disableAutostart,
};

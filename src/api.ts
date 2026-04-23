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
  /** Full plain-text body. Older messages ingested before the
   *  body_plain column landed have null here; EmailDetail falls back
   *  to `snippet` in that case. */
  body_plain: string | null;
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
  | "dinner"
  | "hangout"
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
  /** Re-fetch from Gmail and re-run the classifier against the latest
   *  prompt. Resolves to the newly generated TL;DR. */
  regenerateTldr: (accountId: number, msgId: string) =>
    invoke<string>("regenerate_tldr", { accountId, msgId }),
  markEventDelivered: (eventId: number) =>
    invoke<void>("mark_event_delivered", { eventId }),
  createEvent: (args: {
    accountId: number;
    kind: EventKind;
    date: string;
    title: string;
    time?: string;
    location?: string;
    notes?: string;
  }) => invoke<CalendarEvent>("create_event", args),
  updateEvent: (args: {
    eventId: number;
    kind: EventKind;
    date: string;
    title: string;
    time?: string;
    location?: string;
    notes?: string;
  }) => invoke<CalendarEvent>("update_event", args),
  deleteEvent: (eventId: number) =>
    invoke<void>("delete_event", { eventId }),
  getPushSettings: () =>
    invoke<{ enabled: boolean; ntfy_topic: string }>("get_push_settings"),
  setPushSettings: (args: { enabled: boolean; ntfyTopic: string }) =>
    invoke<void>("set_push_settings", {
      enabled: args.enabled,
      ntfyTopic: args.ntfyTopic,
    }),
  sendTestPush: () => invoke<void>("send_test_push"),
  setUnreadIndicator: (count: number) =>
    invoke<void>("set_unread_indicator", { count }),
  isAutostartEnabled,
  enableAutostart,
  disableAutostart,
};

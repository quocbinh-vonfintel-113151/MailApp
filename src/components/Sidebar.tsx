import { useState } from "react";
import { Account, AccountScope, api } from "../api";
import { AccountSwitcher } from "./AccountSwitcher";

export type Tab =
  | "respond"
  | "calendar"
  | "important"
  | "archive"
  | "pending"
  | "other"
  | "settings";

const TABS: { key: Exclude<Tab, "settings">; label: string }[] = [
  { key: "respond", label: "Should respond" },
  { key: "calendar", label: "Calendar" },
  { key: "important", label: "Important" },
  { key: "archive", label: "Archive" },
  { key: "pending", label: "Pending" },
  { key: "other", label: "Everything else" },
];

type Props = {
  accounts: Account[];
  scope: AccountScope;
  onScopeChange: (s: AccountScope) => void;
  active: Tab;
  onTabChange: (t: Tab) => void;
  unread: Record<string, number>;
  onSynced: () => void;
};

export function Sidebar({
  accounts,
  scope,
  onScopeChange,
  active,
  onTabChange,
  unread,
  onSynced,
}: Props) {
  const [syncing, setSyncing] = useState(false);

  async function onSyncNow() {
    setSyncing(true);
    try {
      await api.syncNow();
      onSynced();
    } catch (e) {
      console.error(e);
    } finally {
      setSyncing(false);
    }
  }

  return (
    <nav className="sidebar">
      <AccountSwitcher accounts={accounts} scope={scope} onChange={onScopeChange} />
      <button
        className="sidebar-sync"
        onClick={onSyncNow}
        disabled={syncing || accounts.length === 0}
        title="Poll Gmail now instead of waiting for the next cycle"
      >
        <span className={`sync-glyph ${syncing ? "spinning" : ""}`} aria-hidden="true">
          ↻
        </span>{" "}
        {syncing ? "Syncing…" : "Sync now"}
      </button>
      <div className="sidebar-tabs">
        {TABS.map((t) => {
          const n = unread[t.key] ?? 0;
          const showBadge = n > 0 && active !== t.key;
          return (
            <button
              key={t.key}
              className={active === t.key ? "active" : ""}
              onClick={() => onTabChange(t.key)}
            >
              <span className="tab-label">{t.label}</span>
              {showBadge && <span className="tab-badge">({n})</span>}
            </button>
          );
        })}
      </div>
      <button
        className={`sidebar-settings ${active === "settings" ? "active" : ""}`}
        onClick={() => onTabChange("settings")}
        title="Settings"
      >
        <span aria-hidden="true">⚙</span> Settings
      </button>
    </nav>
  );
}

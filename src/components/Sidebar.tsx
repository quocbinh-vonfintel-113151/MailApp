import { useState } from "react";
import { Account, AccountScope, api } from "../api";
import { AccountSwitcher } from "./AccountSwitcher";
import { MSG_DRAG_TYPE } from "./EmailList";

export type Tab =
  | "respond"
  | "calendar"
  | "important"
  | "archive"
  | "pending"
  | "other"
  | "settings";

type TabEntry = { key: Exclude<Tab, "settings">; label: string; icon: string };

// Sidebar is grouped into two sections: "Attention" (things that want the
// user to do something) and "Reference" (things the user looks at). Order
// within each section is roughly urgency-descending.
const SECTIONS: { title: string; tabs: TabEntry[] }[] = [
  {
    title: "Attention",
    tabs: [
      { key: "respond",  label: "Should respond", icon: "↩" },
      { key: "important", label: "Important",     icon: "★" },
      { key: "pending",  label: "Pending",        icon: "◴" },
    ],
  },
  {
    title: "Reference",
    tabs: [
      { key: "calendar", label: "Calendar",        icon: "▦" },
      { key: "archive",  label: "Archive",         icon: "▣" },
      { key: "other",    label: "Everything else", icon: "≡" },
    ],
  },
];

// Drag-to-reclassify is only meaningful for label-backed tabs.
const DROPPABLE_LABELS = new Set(["respond", "important", "archive", "pending", "other"]);

type Props = {
  accounts: Account[];
  scope: AccountScope;
  onScopeChange: (s: AccountScope) => void;
  active: Tab;
  onTabChange: (t: Tab) => void;
  unread: Record<string, number>;
  onSynced: () => void;
  onReclassified: () => void;
};

export function Sidebar({
  accounts,
  scope,
  onScopeChange,
  active,
  onTabChange,
  unread,
  onSynced,
  onReclassified,
}: Props) {
  const [syncing, setSyncing] = useState(false);
  const [dragOver, setDragOver] = useState<string | null>(null);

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

  function canDrop(key: string) {
    return DROPPABLE_LABELS.has(key) && key !== active;
  }

  async function handleDrop(e: React.DragEvent<HTMLButtonElement>, key: string) {
    e.preventDefault();
    setDragOver(null);
    if (!canDrop(key)) return;
    const payload = e.dataTransfer.getData(MSG_DRAG_TYPE);
    if (!payload) return;
    try {
      const { account_id, id } = JSON.parse(payload) as {
        account_id: number;
        id: string;
      };
      await api.reclassifyMessage(account_id, id, key);
      onReclassified();
    } catch (err) {
      console.error(err);
    }
  }

  return (
    <nav className="sidebar">
      <AccountSwitcher accounts={accounts} scope={scope} onChange={onScopeChange} />
      <div className="sidebar-tabs">
        {SECTIONS.map((section, i) => (
          <div key={section.title} className={`sidebar-section ${i > 0 ? "with-gap" : ""}`}>
            <div className="section-head">{section.title}</div>
            {section.tabs.map((t) => {
              const n = unread[t.key] ?? 0;
              const showBadge = n > 0 && active !== t.key;
              const droppable = canDrop(t.key);
              const isDragTarget = dragOver === t.key && droppable;
              return (
                <button
                  key={t.key}
                  className={[
                    active === t.key ? "active" : "",
                    isDragTarget ? "drop-target" : "",
                  ].join(" ")}
                  onClick={() => onTabChange(t.key)}
                  onDragOver={(e) => {
                    if (!droppable) return;
                    if (!e.dataTransfer.types.includes(MSG_DRAG_TYPE)) return;
                    e.preventDefault();
                    e.dataTransfer.dropEffect = "move";
                  }}
                  onDragEnter={() => droppable && setDragOver(t.key)}
                  onDragLeave={() => setDragOver((cur) => (cur === t.key ? null : cur))}
                  onDrop={(e) => handleDrop(e, t.key)}
                >
                  <span className="tab-left">
                    <span className="tab-icon" aria-hidden="true">{t.icon}</span>
                    <span className="tab-label">{t.label}</span>
                  </span>
                  {showBadge && <span className="tab-badge">({n})</span>}
                </button>
              );
            })}
          </div>
        ))}
      </div>
      <button
        className="sidebar-sync"
        onClick={onSyncNow}
        disabled={syncing || accounts.length === 0}
        title="Poll Gmail now instead of waiting for the next cycle"
      >
        <span className={`sync-glyph ${syncing ? "spinning" : ""}`} aria-hidden="true">
          ↻
        </span>{" "}
        {syncing ? "Syncing…" : "Sync"}
      </button>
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

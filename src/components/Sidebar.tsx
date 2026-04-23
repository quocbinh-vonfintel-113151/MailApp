import { useState } from "react";
import { Account, api } from "../api";
import { MSG_DRAG_TYPE, MSG_DRAG_TYPE_MANY } from "./EmailList";

export type Tab =
  | "respond"
  | "calendar"
  | "important"
  | "archive"
  | "pending"
  | "responded"
  | "other"
  | "settings";

type TabEntry = { key: Exclude<Tab, "settings">; label: string; icon: string };

// Display titles for the page-title header above the email list. Kept in
// lockstep with SECTIONS below -- a single source of truth for "what the
// tab is called" is nice because the sidebar button and the page headline
// should never drift apart.
export const TAB_TITLES: Record<Exclude<Tab, "settings" | "calendar">, string> = {
  respond: "Should respond",
  important: "Important",
  pending: "Pending",
  responded: "Handled",
  archive: "Archive",
  other: "Everything else",
};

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
      { key: "calendar",  label: "Calendar",        icon: "▦" },
      { key: "responded", label: "Handled",         icon: "✓" },
      { key: "archive",   label: "Archive",         icon: "▣" },
      { key: "other",     label: "Everything else", icon: "≡" },
    ],
  },
];

// Drag-to-reclassify is only meaningful for label-backed tabs.
const DROPPABLE_LABELS = new Set([
  "respond",
  "important",
  "archive",
  "pending",
  "responded",
  "other",
]);

type Props = {
  accounts: Account[];
  active: Tab;
  onTabChange: (t: Tab) => void;
  unread: Record<string, number>;
  onSynced: () => void;
  onReclassified: () => void;
};

export function Sidebar({
  accounts,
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
    if (!DROPPABLE_LABELS.has(key) || key === active) return false;
    // Responded is a dead-end label reachable only from Should respond:
    // you can only mark something responded if you'd decided to respond
    // to it in the first place.
    if (key === "responded" && active !== "respond") return false;
    return true;
  }

  async function handleDrop(e: React.DragEvent<HTMLButtonElement>, key: string) {
    e.preventDefault();
    setDragOver(null);
    if (!canDrop(key)) return;
    try {
      // Prefer the multi-row payload; fall back to the single-row one
      // for backwards compat with any DataTransfer that didn't carry it.
      const manyRaw = e.dataTransfer.getData(MSG_DRAG_TYPE_MANY);
      let rows: { account_id: number; id: string }[];
      if (manyRaw) {
        rows = JSON.parse(manyRaw);
      } else {
        const single = e.dataTransfer.getData(MSG_DRAG_TYPE);
        if (!single) return;
        rows = [JSON.parse(single)];
      }
      for (const r of rows) {
        try {
          await api.reclassifyMessage(r.account_id, r.id, key);
        } catch (err) {
          console.error(err);
        }
      }
      onReclassified();
    } catch (err) {
      console.error(err);
    }
  }

  return (
    <nav className="sidebar">
      {/* Brand header. Italic serif + small-caps tagline sits above every
          nav section; CSS per-theme retypes the word so each theme gets its
          own version of the masthead. */}
      <div className="sidebar-brand" aria-hidden="false">
        <div className="sidebar-brand-name">tldr</div>
        <div className="sidebar-brand-tag">Est. MMXXVI</div>
      </div>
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
                    const types = e.dataTransfer.types;
                    if (
                      !types.includes(MSG_DRAG_TYPE) &&
                      !types.includes(MSG_DRAG_TYPE_MANY)
                    ) {
                      return;
                    }
                    e.preventDefault();
                    e.dataTransfer.dropEffect = "move";
                  }}
                  onDragEnter={() => droppable && setDragOver(t.key)}
                  onDragLeave={() => setDragOver((cur) => (cur === t.key ? null : cur))}
                  onDrop={(e) => handleDrop(e, t.key)}
                >
                  <span className="tab-left">
                    <span className="tab-label">{t.label}</span>
                  </span>
                  {showBadge && <span className="tab-badge">{n}</span>}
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

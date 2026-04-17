import { Account, AccountScope } from "../api";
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
};

export function Sidebar({ accounts, scope, onScopeChange, active, onTabChange }: Props) {
  return (
    <nav className="sidebar">
      <AccountSwitcher accounts={accounts} scope={scope} onChange={onScopeChange} />
      <div className="sidebar-tabs">
        {TABS.map((t) => (
          <button
            key={t.key}
            className={active === t.key ? "active" : ""}
            onClick={() => onTabChange(t.key)}
          >
            {t.label}
          </button>
        ))}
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

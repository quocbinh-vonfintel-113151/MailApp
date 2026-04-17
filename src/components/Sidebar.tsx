import { Account, AccountScope } from "../api";
import { AccountSwitcher } from "./AccountSwitcher";

export type Tab =
  | "important"
  | "amazon"
  | "calendar"
  | "archive"
  | "junk"
  | "other"
  | "settings";

const TABS: { key: Tab; label: string }[] = [
  { key: "important", label: "Important matters" },
  { key: "amazon", label: "Amazon orders" },
  { key: "calendar", label: "Calendar" },
  { key: "archive", label: "Archive" },
  { key: "junk", label: "Junk" },
  { key: "other", label: "Everything else" },
  { key: "settings", label: "Settings" },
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
      {TABS.map((t) => (
        <button
          key={t.key}
          className={active === t.key ? "active" : ""}
          onClick={() => onTabChange(t.key)}
        >
          {t.label}
        </button>
      ))}
    </nav>
  );
}

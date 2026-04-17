import { useEffect, useState } from "react";
import { api, Account, AccountScope } from "./api";
import { Sidebar, Tab } from "./components/Sidebar";
import { EmailList } from "./components/EmailList";
import { CalendarView } from "./components/Calendar/CalendarView";
import { Settings } from "./components/Settings";

export function App() {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [scope, setScope] = useState<AccountScope>({ kind: "all" });
  const [tab, setTab] = useState<Tab>("important");

  useEffect(() => {
    api.listAccounts().then(setAccounts).catch(console.error);
  }, []);

  const labelForTab: Record<Exclude<Tab, "calendar" | "archive" | "settings">, string> = {
    important: "important",
    amazon: "amazon",
    junk: "junk",
    other: "other",
  };

  return (
    <div className="app">
      <Sidebar
        accounts={accounts}
        scope={scope}
        onScopeChange={setScope}
        active={tab}
        onTabChange={setTab}
      />
      <main className="main">
        {tab === "calendar" ? (
          <CalendarView scope={scope} />
        ) : tab === "settings" ? (
          <Settings accounts={accounts} onAccountsChanged={setAccounts} />
        ) : tab === "archive" ? (
          <div>
            <h2>Archive</h2>
            <p style={{ color: "var(--fg-muted)" }}>
              Archived attachments (lease, tax, legal) will appear here.
            </p>
          </div>
        ) : (
          <EmailList scope={scope} label={labelForTab[tab]} />
        )}
      </main>
    </div>
  );
}

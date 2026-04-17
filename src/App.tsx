import { useEffect, useState } from "react";
import { api, Account, AccountScope } from "./api";
import { Sidebar, Tab } from "./components/Sidebar";
import { EmailList } from "./components/EmailList";
import { CalendarView } from "./components/Calendar/CalendarView";
import { Settings } from "./components/Settings";

export function App() {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [scope, setScope] = useState<AccountScope>({ kind: "all" });
  const [tab, setTab] = useState<Tab>("respond");

  useEffect(() => {
    api.listAccounts().then(setAccounts).catch(console.error);
  }, []);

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
        ) : (
          <EmailList scope={scope} label={tab} />
        )}
      </main>
    </div>
  );
}

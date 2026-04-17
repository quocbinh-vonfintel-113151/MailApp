import { useCallback, useEffect, useState } from "react";
import { api, Account, AccountScope } from "./api";
import { Sidebar, Tab } from "./components/Sidebar";
import { EmailList } from "./components/EmailList";
import { CalendarView } from "./components/Calendar/CalendarView";
import { Settings } from "./components/Settings";

// Tabs that back a real message label and can carry an unread badge.
const LABEL_TABS = ["respond", "important", "archive", "pending", "other"] as const;

export function App() {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [scope, setScope] = useState<AccountScope>({ kind: "all" });
  const [tab, setTab] = useState<Tab>("respond");
  const [unread, setUnread] = useState<Record<string, number>>({});

  const refreshUnread = useCallback(() => {
    api.unreadCounts().then(setUnread).catch(console.error);
  }, []);

  useEffect(() => {
    api.listAccounts().then(setAccounts).catch(console.error);
    refreshUnread();
    const t = setInterval(refreshUnread, 30_000);
    return () => clearInterval(t);
  }, [refreshUnread]);

  // Mark the active label-tab as seen on entry. Keeps the badge-semantics
  // of "a message I haven't seen yet" tied to actual tab opens.
  useEffect(() => {
    if ((LABEL_TABS as readonly string[]).includes(tab)) {
      api.markTabSeen(tab).then(refreshUnread).catch(console.error);
    }
  }, [tab, refreshUnread]);

  return (
    <div className="app">
      <Sidebar
        accounts={accounts}
        scope={scope}
        onScopeChange={setScope}
        active={tab}
        onTabChange={setTab}
        unread={unread}
        onSynced={refreshUnread}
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

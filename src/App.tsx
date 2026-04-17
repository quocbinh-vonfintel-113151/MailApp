import { useCallback, useEffect, useState } from "react";
import { api, Account, AccountScope } from "./api";
import { Sidebar, Tab } from "./components/Sidebar";
import { EmailList, MSG_DRAG_TYPE } from "./components/EmailList";
import { CalendarView } from "./components/Calendar/CalendarView";
import { Settings } from "./components/Settings";

const LABEL_TABS = ["respond", "important", "archive", "pending", "other"] as const;

export function App() {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [scope, setScope] = useState<AccountScope>({ kind: "all" });
  const [tab, setTab] = useState<Tab>("respond");
  const [unread, setUnread] = useState<Record<string, number>>({});
  // Bumped after a drag-drop reclassify; EmailList watches it and re-fetches.
  const [messagesVersion, setMessagesVersion] = useState(0);

  const refreshUnread = useCallback(() => {
    api.unreadCounts().then(setUnread).catch(console.error);
  }, []);

  const afterReclassify = useCallback(() => {
    setMessagesVersion((v) => v + 1);
    refreshUnread();
  }, [refreshUnread]);

  useEffect(() => {
    api.listAccounts().then(setAccounts).catch(console.error);
    refreshUnread();
    const t = setInterval(refreshUnread, 30_000);
    return () => clearInterval(t);
  }, [refreshUnread]);

  useEffect(() => {
    if ((LABEL_TABS as readonly string[]).includes(tab)) {
      api.markTabSeen(tab).then(refreshUnread).catch(console.error);
    }
  }, [tab, refreshUnread]);

  // Without window-level handlers, HTML5 shows a "forbidden" cursor
  // anywhere outside the sidebar drop targets. Accepting the drag at the
  // window level with dropEffect = "move" keeps the cursor consistent;
  // the top-level drop is a silent no-op so only the sidebar tab handlers
  // actually reclassify.
  useEffect(() => {
    const onDragOver = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes(MSG_DRAG_TYPE)) {
        e.preventDefault();
        e.dataTransfer.dropEffect = "move";
      }
    };
    const onDrop = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes(MSG_DRAG_TYPE)) {
        e.preventDefault();
      }
    };
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("drop", onDrop);
    };
  }, []);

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
        onReclassified={afterReclassify}
      />
      <main className="main">
        {tab === "calendar" ? (
          <CalendarView scope={scope} />
        ) : tab === "settings" ? (
          <Settings accounts={accounts} onAccountsChanged={setAccounts} />
        ) : (
          <EmailList scope={scope} label={tab} version={messagesVersion} />
        )}
      </main>
    </div>
  );
}

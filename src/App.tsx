import { useCallback, useEffect, useState } from "react";
import { api, Account, AccountScope } from "./api";
import { Sidebar, Tab } from "./components/Sidebar";
import { EmailList, MSG_DRAG_TYPE } from "./components/EmailList";
import { CalendarView } from "./components/Calendar/CalendarView";
import { Settings, Theme, THEMES, Indicator, INDICATORS } from "./components/Settings";

const LABEL_TABS = ["respond", "important", "archive", "pending", "other"] as const;
const THEME_STORAGE_KEY = "mailapp:theme";
const INDICATOR_STORAGE_KEY = "mailapp:indicator";

function loadTheme(): Theme {
  const saved = localStorage.getItem(THEME_STORAGE_KEY);
  if (saved && (THEMES as readonly string[]).includes(saved)) return saved as Theme;
  return "paper";
}

function loadIndicator(): Indicator {
  const saved = localStorage.getItem(INDICATOR_STORAGE_KEY);
  if (saved && (INDICATORS as readonly string[]).includes(saved)) return saved as Indicator;
  return "stripe";
}

export function App() {
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [scope, setScope] = useState<AccountScope>({ kind: "all" });
  const [tab, setTab] = useState<Tab>("respond");
  const [unread, setUnread] = useState<Record<string, number>>({});
  const [messagesVersion, setMessagesVersion] = useState(0);
  const [theme, setTheme] = useState<Theme>(loadTheme);
  const [indicator, setIndicator] = useState<Indicator>(loadIndicator);

  const refreshUnread = useCallback(() => {
    api.unreadCounts().then(setUnread).catch(console.error);
  }, []);

  const afterReclassify = useCallback(() => {
    setMessagesVersion((v) => v + 1);
    refreshUnread();
  }, [refreshUnread]);

  const handleTabChange = useCallback((t: Tab) => {
    setTab(t);
    setMessagesVersion((v) => v + 1);
  }, []);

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

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem(THEME_STORAGE_KEY, theme);
  }, [theme]);

  useEffect(() => {
    document.documentElement.setAttribute("data-indicator", indicator);
    localStorage.setItem(INDICATOR_STORAGE_KEY, indicator);
  }, [indicator]);

  // Flip the taskbar icon to the badged variant whenever any label-tab
  // has a new message the user hasn't opened yet.
  useEffect(() => {
    const hasUnread = Object.values(unread).some((n) => n > 0);
    api.setUnreadIndicator(hasUnread).catch(console.error);
  }, [unread]);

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
        onTabChange={handleTabChange}
        unread={unread}
        onSynced={refreshUnread}
        onReclassified={afterReclassify}
      />
      <main className="main">
        {tab === "calendar" ? (
          <CalendarView scope={scope} />
        ) : tab === "settings" ? (
          <Settings
            accounts={accounts}
            onAccountsChanged={setAccounts}
            theme={theme}
            onThemeChange={setTheme}
            indicator={indicator}
            onIndicatorChange={setIndicator}
          />
        ) : (
          <EmailList
            scope={scope}
            label={tab}
            version={messagesVersion}
            indicator={indicator}
            accounts={accounts}
          />
        )}
      </main>
    </div>
  );
}

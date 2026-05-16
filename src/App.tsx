import { useCallback, useEffect, useState } from "react";
import { api, Account, AccountScope } from "./api";
import { Sidebar, Tab } from "./components/Sidebar";
import { EmailList, MSG_DRAG_TYPE } from "./components/EmailList";
import { CalendarView } from "./components/Calendar/CalendarView";
import {
  Settings, Theme, THEMES, Indicator, INDICATORS,
  Scrollbar, SCROLLBARS,
} from "./components/Settings";
// Version baked in by Vite at build time. Stays in lockstep with the
// Tauri bundle version because we bump package.json, tauri.conf.json,
// and Cargo.toml together on every release.
import pkg from "../package.json";
const APP_VERSION = pkg.version as string;

const THEME_STORAGE_KEY = "mailapp:theme";
const INDICATOR_STORAGE_KEY = "mailapp:indicator";
const SCROLLBAR_STORAGE_KEY = "mailapp:scrollbar";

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

function loadScrollbar(): Scrollbar {
  const saved = localStorage.getItem(SCROLLBAR_STORAGE_KEY);
  if (saved && (SCROLLBARS as readonly string[]).includes(saved)) return saved as Scrollbar;
  return "always";
}

export function App() {
  const [accounts, setAccounts] = useState<Account[]>([]);
  // Scope was driven by the sidebar AccountSwitcher; now that the
  // switcher is gone the main view always shows every linked account.
  // Keeping the state constant (instead of hardcoding at the callsite)
  // leaves a cheap hook for re-introducing a scope picker later.
  const [scope] = useState<AccountScope>({ kind: "all" });
  const [tab, setTab] = useState<Tab>("respond");
  const [unread, setUnread] = useState<Record<string, number>>({});
  const [messagesVersion, setMessagesVersion] = useState(0);
  const [theme, setTheme] = useState<Theme>(loadTheme);
  const [indicator, setIndicator] = useState<Indicator>(loadIndicator);
  const [scrollbar, setScrollbar] = useState<Scrollbar>(loadScrollbar);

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

  // (tab-level markTabSeen was removed when unread moved to per-message
  // seen tracking. Badges now reflect UNREAD messages, cleared only when
  // the user clicks into the message itself.)

  useEffect(() => {
    document.documentElement.setAttribute("data-scrollbar", scrollbar);
    localStorage.setItem(SCROLLBAR_STORAGE_KEY, scrollbar);
  }, [scrollbar]);

  useEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
    localStorage.setItem(THEME_STORAGE_KEY, theme);
  }, [theme]);

  useEffect(() => {
    document.documentElement.setAttribute("data-indicator", indicator);
    localStorage.setItem(INDICATOR_STORAGE_KEY, indicator);
  }, [indicator]);

  // Stamp the total unread count on the taskbar icon so it reads like
  // Discord: plain envelope at 0, 1..9 counted, 9+ past that.
  useEffect(() => {
    const total = Object.values(unread).reduce((a, b) => a + b, 0);
    api.setUnreadIndicator(total).catch(console.error);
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
        active={tab}
        onTabChange={handleTabChange}
        unread={unread}
        onSynced={refreshUnread}
        onReclassified={afterReclassify}
      />
      <main className="main">
        {tab === "calendar" ? (
          <CalendarView scope={scope} accounts={accounts} />
        ) : tab === "settings" ? (
          <Settings
            accounts={accounts}
            onAccountsChanged={setAccounts}
            theme={theme}
            onThemeChange={setTheme}
            indicator={indicator}
            onIndicatorChange={setIndicator}
            scrollbar={scrollbar}
            onScrollbarChange={setScrollbar}
          />
        ) : (
          <EmailList
            scope={scope}
            label={tab}
            version={messagesVersion}
            indicator={indicator}
            accounts={accounts}
            onSeenChange={refreshUnread}
          />
        )}
      </main>
      {/* Tiny app version stamp in the bottom-right corner. Baked at
          build time from package.json; lives outside the theme flow so
          every theme sees it without needing its own rule. */}
      <div className="app-version" aria-hidden="true">v{APP_VERSION}</div>
    </div>
  );
}

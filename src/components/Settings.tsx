import { useEffect, useState } from "react";
import { Account, api } from "../api";
import { accountColor } from "../accountColor";

export type Theme = "paper" | "printstream" | "modern" | "elegant" | "quiet";
export const THEMES: readonly Theme[] = [
  "paper",
  "printstream",
  "modern",
  "elegant",
  "quiet",
] as const;

export type Indicator = "stripe" | "dot" | "avatar";
export const INDICATORS: readonly Indicator[] = ["stripe", "dot", "avatar"] as const;

export type Scrollbar = "always" | "hover";
export const SCROLLBARS: readonly Scrollbar[] = ["always", "hover"] as const;

type ThemeSwatches = { name: string; desc: string; colors: string[] };

const THEME_INFO: Record<Theme, ThemeSwatches> = {
  paper: {
    name: "Warm paper",
    desc: "Cream background, serif subjects",
    colors: ["#faf7f2", "#ffffff", "#c2410c", "#1e1b16"],
  },
  printstream: {
    name: "Print Stream",
    desc: "Stark white, heavy display sans, holographic accents",
    colors: ["#f2f2ef", "#ffffff", "#0a0a0a", "#c7b6f0"],
  },
  modern: {
    name: "Modern",
    desc: "Soft whites, rounded corners, indigo accent — contemporary SaaS",
    colors: ["#fafafa", "#ffffff", "#6366f1", "#0f1115"],
  },
  elegant: {
    name: "Elegant",
    desc: "Ivory + forest, italic serif display — refined editorial",
    colors: ["#f4efe7", "#fbf8f2", "#3d5a45", "#1b1a17"],
  },
  quiet: {
    name: "Quiet Library",
    desc: "Ivory + sage + walnut, italic Cormorant — light academia",
    colors: ["#f5f0e4", "#fbf7ec", "#5d7348", "#6b4a2a"],
  },
};

const INDICATOR_INFO: Record<Indicator, { name: string; desc: string }> = {
  stripe: { name: "Left stripe", desc: "Thin colored bar on the leading edge" },
  dot:    { name: "Colored dot", desc: "Small dot before the sender line" },
  avatar: { name: "Initials avatar", desc: "Round badge with the first letter" },
};

const SCROLLBAR_INFO: Record<Scrollbar, { name: string; desc: string }> = {
  always: { name: "Always visible", desc: "Slim accent bar pinned to the right" },
  hover:  { name: "Auto-hide", desc: "Invisible at rest; fades in on hover" },
};

// Fixed sample color used in mockup previews so they read the same
// regardless of how many accounts are actually linked.
const PREVIEW_COLOR = "#3b82f6";

function IndicatorMockup({ indicator }: { indicator: Indicator }) {
  const style = { ["--account-color" as string]: PREVIEW_COLOR };
  return (
    <div className={`indicator-mockup mockup-${indicator}`} style={style} aria-hidden="true">
      {indicator === "avatar" && (
        <div className="mock-avatar">
          <span className="mock-avatar-mark mock-avatar-mark-top" />
          <span className="mock-avatar-initial">Z</span>
          <span className="mock-avatar-mark mock-avatar-mark-bottom" />
        </div>
      )}
      <div className="mock-content">
        <div className="mock-from">
          {indicator === "dot" && <span className="mock-dot" />}
          z@gmail.com
        </div>
        <div className="mock-subject">Subject line</div>
      </div>
    </div>
  );
}

function ThemeMockup({ info }: { info: ThemeSwatches }) {
  return (
    <div className="theme-mockup" aria-hidden="true">
      {info.colors.map((c, i) => (
        <div key={i} className="theme-mockup-sw" style={{ background: c }} />
      ))}
    </div>
  );
}

type Props = {
  accounts: Account[];
  onAccountsChanged: (next: Account[]) => void;
  theme: Theme;
  onThemeChange: (t: Theme) => void;
  indicator: Indicator;
  onIndicatorChange: (i: Indicator) => void;
  scrollbar: Scrollbar;
  onScrollbarChange: (s: Scrollbar) => void;
};

// Tab ids. "dev" only shows up in dev builds, so we narrow per-build.
type TabId = "appearance" | "accounts" | "startup" | "notifications" | "dev";

export function Settings({
  accounts,
  onAccountsChanged,
  theme,
  onThemeChange,
  indicator,
  onIndicatorChange,
  scrollbar,
  onScrollbarChange,
}: Props) {
  const [autostart, setAutostartLocal] = useState<boolean | null>(null);
  const [tab, setTab] = useState<TabId>("appearance");
  const [pushEnabled, setPushEnabled] = useState<boolean>(false);
  const [ntfyTopic, setNtfyTopic] = useState<string>("");
  const [pushSavedAt, setPushSavedAt] = useState<number | null>(null);

  useEffect(() => {
    api.isAutostartEnabled().then(setAutostartLocal).catch((e) => {
      console.error(e);
      setAutostartLocal(false);
    });
    api.getPushSettings().then((s) => {
      setPushEnabled(s.enabled);
      setNtfyTopic(s.ntfy_topic);
    }).catch((e) => {
      console.error(e);
    });
  }, []);

  async function savePushSettings(next: { enabled: boolean; ntfyTopic: string }) {
    try {
      await api.setPushSettings(next);
      setPushSavedAt(Date.now());
    } catch (e) {
      console.error(e);
      alert(`Failed to save push settings: ${e}`);
    }
  }

  async function sendTestPush() {
    try {
      await api.sendTestPush();
      alert("Test push sent — check your phone.");
    } catch (e) {
      console.error(e);
      alert(`Test push failed: ${e}`);
    }
  }

  async function toggleAutostart(next: boolean) {
    try {
      if (next) await api.enableAutostart();
      else await api.disableAutostart();
      setAutostartLocal(next);
    } catch (e) {
      console.error(e);
      alert(`Failed to ${next ? "enable" : "disable"} autostart: ${e}`);
    }
  }

  async function addAccount() {
    try {
      await api.startOAuth();
      const next = await api.listAccounts();
      onAccountsChanged(next);
    } catch (e) {
      console.error(e);
      alert(`Failed to add account: ${e}`);
    }
  }

  async function removeAccount(email: string) {
    if (!confirm(`Remove ${email}? This deletes its local cache and token.`)) return;
    await api.removeAccount(email);
    const next = await api.listAccounts();
    onAccountsChanged(next);
  }

  const isDev = import.meta.env.DEV;

  return (
    <section className="settings-pane settings-tabs">
      <nav className="settings-rail" aria-label="Settings sections">
        <div className="settings-rail-title">Settings</div>
        <button
          className={`settings-rail-item ${tab === "appearance" ? "active" : ""}`}
          onClick={() => setTab("appearance")}
        >
          Appearance
        </button>
        <button
          className={`settings-rail-item ${tab === "accounts" ? "active" : ""}`}
          onClick={() => setTab("accounts")}
        >
          Accounts
        </button>
        <button
          className={`settings-rail-item ${tab === "startup" ? "active" : ""}`}
          onClick={() => setTab("startup")}
        >
          Startup
        </button>
        <button
          className={`settings-rail-item ${tab === "notifications" ? "active" : ""}`}
          onClick={() => setTab("notifications")}
        >
          Notifications
        </button>
        {isDev && (
          <>
            <div className="settings-rail-sep" aria-hidden="true" />
            <button
              className={`settings-rail-item dev ${tab === "dev" ? "active" : ""}`}
              onClick={() => setTab("dev")}
            >
              Dev tools
            </button>
          </>
        )}
      </nav>

      <div className="settings-body">
        {tab === "appearance" && (
          <>
            <h3>Theme</h3>
            <div className="picker-list">
              {THEMES.map((t) => {
                const info = THEME_INFO[t];
                return (
                  <button
                    key={t}
                    className={`picker-option ${theme === t ? "active" : ""}`}
                    onClick={() => onThemeChange(t)}
                  >
                    <div className="picker-option-text">
                      <div className="picker-name">{info.name}</div>
                      <div className="picker-desc">{info.desc}</div>
                    </div>
                    <ThemeMockup info={info} />
                  </button>
                );
              })}
            </div>

            <h3>Inbox indicator</h3>
            <div className="picker-list">
              {INDICATORS.map((i) => {
                const info = INDICATOR_INFO[i];
                return (
                  <button
                    key={i}
                    className={`picker-option ${indicator === i ? "active" : ""}`}
                    onClick={() => onIndicatorChange(i)}
                  >
                    <div className="picker-option-text">
                      <div className="picker-name">{info.name}</div>
                      <div className="picker-desc">{info.desc}</div>
                    </div>
                    <IndicatorMockup indicator={i} />
                  </button>
                );
              })}
            </div>

            <h3>Scrollbar</h3>
            <div className="picker-list">
              {SCROLLBARS.map((s) => {
                const info = SCROLLBAR_INFO[s];
                return (
                  <button
                    key={s}
                    className={`picker-option ${scrollbar === s ? "active" : ""}`}
                    onClick={() => onScrollbarChange(s)}
                  >
                    <div className="picker-option-text">
                      <div className="picker-name">{info.name}</div>
                      <div className="picker-desc">{info.desc}</div>
                    </div>
                  </button>
                );
              })}
            </div>
          </>
        )}

        {tab === "accounts" && (
          <>
            <h3>Accounts</h3>
            {accounts.length === 0 ? (
              <p style={{ color: "var(--fg-muted)" }}>No accounts linked yet.</p>
            ) : (
              <ul style={{ listStyle: "none", padding: 0 }}>
                {accounts.map((a) => (
                  <li
                    key={a.id}
                    style={{ display: "flex", gap: 12, alignItems: "center", padding: "6px 0" }}
                  >
                    <span
                      style={{
                        width: 10,
                        height: 10,
                        borderRadius: "50%",
                        background: accountColor(a.id, accounts),
                        flexShrink: 0,
                      }}
                      aria-hidden="true"
                    />
                    <span style={{ flex: 1 }}>{a.email}</span>
                    <button onClick={() => removeAccount(a.email)}>Remove</button>
                  </li>
                ))}
              </ul>
            )}
            <button onClick={addAccount}>+ Add account</button>
          </>
        )}

        {tab === "startup" && (
          <>
            <h3>Start with Windows</h3>
            <label className="autostart-toggle">
              <input
                type="checkbox"
                checked={autostart ?? false}
                disabled={autostart === null}
                onChange={(e) => toggleAutostart(e.target.checked)}
              />
              <span>Launch MailApp automatically when I sign in</span>
            </label>
          </>
        )}

        {tab === "notifications" && (
          <>
            <h3>Push to phone (ntfy)</h3>
            <p style={{ color: "var(--fg-muted)", fontSize: 12, maxWidth: 560, marginTop: 0 }}>
              MailApp fires a push when a new email lands in <b>Should respond</b>.
              Install the free <a
                href="https://ntfy.sh"
                target="_blank"
                rel="noreferrer"
                style={{ color: "var(--accent)" }}
              >ntfy</a> app on your phone (iOS / Android), subscribe to a
              topic you invent (e.g. <code>mailapp-{'<random>'}-qj8f9a</code>),
              then paste the full URL below. Anyone with the URL can
              send you a push, so pick a long random name.
            </p>

            <label className="autostart-toggle">
              <input
                type="checkbox"
                checked={pushEnabled}
                onChange={(e) => {
                  const next = e.target.checked;
                  setPushEnabled(next);
                  savePushSettings({ enabled: next, ntfyTopic });
                }}
              />
              <span>Send "Should respond" pushes to phone</span>
            </label>

            <label className="add-event-label" style={{ maxWidth: 560, marginTop: 12 }}>
              ntfy topic URL
              <input
                type="text"
                value={ntfyTopic}
                onChange={(e) => setNtfyTopic(e.target.value)}
                onBlur={() =>
                  savePushSettings({ enabled: pushEnabled, ntfyTopic })
                }
                placeholder="https://ntfy.sh/mailapp-yourname-xxxxxx"
                spellCheck={false}
                style={{ fontFamily: "ui-monospace, monospace" }}
              />
            </label>

            <div style={{ display: "flex", gap: 10, alignItems: "center", marginTop: 12 }}>
              <button onClick={sendTestPush} disabled={!ntfyTopic.trim()}>
                Send test push
              </button>
              {pushSavedAt && (
                <span style={{ color: "var(--fg-muted)", fontSize: 11 }}>
                  Saved.
                </span>
              )}
            </div>
          </>
        )}

        {tab === "dev" && isDev && (
          <>
            <h3>Dev tools</h3>
            <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
              <button
                onClick={async () => {
                  try {
                    const n = await api.backfillRecent(10);
                    alert(`Backfilled ${n} recent message(s).`);
                  } catch (e) {
                    console.error(e);
                    alert(`Backfill failed: ${e}`);
                  }
                }}
              >
                Pull last 10 messages
              </button>
              <button
                onClick={async () => {
                  try {
                    const n = await api.backfillRecent(30);
                    alert(`Backfilled ${n} recent message(s).`);
                  } catch (e) {
                    console.error(e);
                    alert(`Backfill failed: ${e}`);
                  }
                }}
              >
                Pull last 30 messages
              </button>
              <button
                onClick={async () => {
                  try {
                    const n = await api.backfillRecent(50);
                    alert(`Backfilled ${n} recent message(s).`);
                  } catch (e) {
                    console.error(e);
                    alert(`Backfill failed: ${e}`);
                  }
                }}
              >
                Pull last 50 messages
              </button>
            </div>
          </>
        )}
      </div>
    </section>
  );
}

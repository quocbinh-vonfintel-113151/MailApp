import { useEffect, useState } from "react";
import { Account, api } from "../api";
import { accountColor } from "../accountColor";

export type Theme = "paper" | "linear" | "terminal";
export const THEMES: readonly Theme[] = ["paper", "linear", "terminal"] as const;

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
  linear: {
    name: "Linear",
    desc: "Cold dark, minimal, lavender accent",
    colors: ["#09090b", "#18181b", "#a78bfa", "#fafafa"],
  },
  terminal: {
    name: "Terminal",
    desc: "Monospace, high contrast, green accent",
    colors: ["#0c0c0c", "#141414", "#22c55e", "#e0e0e0"],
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
      {indicator === "avatar" && <div className="mock-avatar">Z</div>}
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

  useEffect(() => {
    api.isAutostartEnabled().then(setAutostartLocal).catch((e) => {
      console.error(e);
      setAutostartLocal(false);
    });
  }, []);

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

  return (
    <section className="settings-pane">
      <h2 style={{ marginTop: 0 }}>Settings</h2>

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

      {import.meta.env.DEV && (
        <>
          <h3>Dev tools</h3>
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
        </>
      )}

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
    </section>
  );
}

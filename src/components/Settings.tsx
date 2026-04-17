import { Account, api } from "../api";
import { accountColor } from "../accountColor";

export type Theme = "paper" | "linear" | "terminal";
export const THEMES: readonly Theme[] = ["paper", "linear", "terminal"] as const;

export type Indicator = "stripe" | "dot" | "avatar" | "pill" | "tint" | "none";
export const INDICATORS: readonly Indicator[] = [
  "stripe",
  "dot",
  "avatar",
  "pill",
  "tint",
  "none",
] as const;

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
  pill:   { name: "Account pill", desc: "Colored chip with the account alias" },
  tint:   { name: "Background tint", desc: "Whole row tinted to account color" },
  none:   { name: "None", desc: "No per-account indicator" },
};

type Props = {
  accounts: Account[];
  onAccountsChanged: (next: Account[]) => void;
  theme: Theme;
  onThemeChange: (t: Theme) => void;
  indicator: Indicator;
  onIndicatorChange: (i: Indicator) => void;
};

export function Settings({
  accounts,
  onAccountsChanged,
  theme,
  onThemeChange,
  indicator,
  onIndicatorChange,
}: Props) {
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
    <section>
      <h2 style={{ marginTop: 0 }}>Settings</h2>

      <h3>Theme</h3>
      <div className="theme-picker">
        {THEMES.map((t) => {
          const info = THEME_INFO[t];
          return (
            <button
              key={t}
              className={theme === t ? "active" : ""}
              onClick={() => onThemeChange(t)}
            >
              <div className="swatches">
                {info.colors.map((c) => (
                  <div key={c} className="sw" style={{ background: c }} />
                ))}
              </div>
              <div className="theme-name">{info.name}</div>
              <div className="theme-desc">{info.desc}</div>
            </button>
          );
        })}
      </div>

      <h3>Inbox indicator</h3>
      <div className="theme-picker">
        {INDICATORS.map((i) => {
          const info = INDICATOR_INFO[i];
          return (
            <button
              key={i}
              className={indicator === i ? "active" : ""}
              onClick={() => onIndicatorChange(i)}
            >
              <div className="theme-name">{info.name}</div>
              <div className="theme-desc">{info.desc}</div>
            </button>
          );
        })}
      </div>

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
                  background: accountColor(a.id),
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

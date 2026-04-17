import { Account, api } from "../api";

type Props = {
  accounts: Account[];
  onAccountsChanged: (next: Account[]) => void;
};

export function Settings({ accounts, onAccountsChanged }: Props) {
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

      <h3>Accounts</h3>
      {accounts.length === 0 ? (
        <p style={{ color: "var(--fg-muted)" }}>No accounts linked yet.</p>
      ) : (
        <ul style={{ listStyle: "none", padding: 0 }}>
          {accounts.map((a) => (
            <li key={a.id} style={{ display: "flex", gap: 12, alignItems: "center", padding: "6px 0" }}>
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

import { Account, AccountScope } from "../api";

type Props = {
  accounts: Account[];
  scope: AccountScope;
  onChange: (s: AccountScope) => void;
};

export function AccountSwitcher({ accounts, scope, onChange }: Props) {
  const value = scope.kind === "all" ? "all" : `one:${scope.value}`;
  return (
    <select
      className="account-switcher"
      value={value}
      onChange={(e) => {
        const v = e.target.value;
        if (v === "all") onChange({ kind: "all" });
        else onChange({ kind: "one", value: Number(v.split(":")[1]) });
      }}
    >
      <option value="all">All accounts</option>
      {accounts.map((a) => (
        <option key={a.id} value={`one:${a.id}`}>
          {a.email}
        </option>
      ))}
    </select>
  );
}

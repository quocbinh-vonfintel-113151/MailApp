import { useEffect, useMemo, useState } from "react";
import { api, Account, AccountScope, MessageSummary } from "../api";
import { EmailDetail } from "./EmailDetail";
import { accountColor, accountInitial } from "../accountColor";
import type { Indicator } from "./Settings";

type Props = {
  scope: AccountScope;
  label: string;
  version: number;
  indicator: Indicator;
  accounts: Account[];
  onSeenChange: () => void;
};

export const MSG_DRAG_TYPE = "application/x-mailapp-msg";

export function EmailList({
  scope,
  label,
  version,
  indicator,
  accounts,
  onSeenChange,
}: Props) {
  const [messages, setMessages] = useState<MessageSummary[]>([]);
  const [selected, setSelected] = useState<MessageSummary | null>(null);

  const emailByAccount = useMemo(() => {
    const m = new Map<number, string>();
    for (const a of accounts) m.set(a.id, a.email);
    return m;
  }, [accounts]);

  useEffect(() => {
    setSelected(null);
    api.listMessages(scope, label).then(setMessages).catch(console.error);
  }, [scope, label, version]);

  async function openMessage(m: MessageSummary) {
    setSelected(m);
    if (!m.seen) await setSeen(m, true);
  }

  async function setSeen(m: MessageSummary, seen: boolean) {
    try {
      await (seen
        ? api.markMessageSeen(m.account_id, m.id)
        : api.markMessageUnseen(m.account_id, m.id));
      setMessages((prev) =>
        prev.map((x) =>
          x.account_id === m.account_id && x.id === m.id ? { ...x, seen } : x,
        ),
      );
      onSeenChange();
    } catch (e) {
      console.error(e);
    }
  }

  function toggleSeen(e: React.MouseEvent, m: MessageSummary) {
    // Prevent the row click that would open the detail view.
    e.stopPropagation();
    setSeen(m, !m.seen);
  }

  if (messages.length === 0) {
    return (
      <p style={{ color: "var(--fg-muted)" }}>
        No messages in this tab yet. Once Gmail sync runs, they&apos;ll appear here.
      </p>
    );
  }

  return (
    <div className="email-pane">
      <div className="email-list">
        {messages.map((m) => {
        const color = accountColor(m.account_id, accounts);
        return (
          <div
            key={`${m.account_id}-${m.id}`}
            className={`email-row ${m.seen ? "seen" : "unseen"}`}
            style={{ ["--account-color" as string]: color }}
            draggable
            onDragStart={(e) => {
              e.dataTransfer.setData(
                MSG_DRAG_TYPE,
                JSON.stringify({ account_id: m.account_id, id: m.id }),
              );
              e.dataTransfer.effectAllowed = "move";
            }}
            onClick={() => openMessage(m)}
          >
            <button
              type="button"
              className="seen-toggle"
              aria-label={m.seen ? "Mark as unseen" : "Mark as seen"}
              title={m.seen ? "Mark as unseen" : "Mark as seen"}
              onClick={(e) => toggleSeen(e, m)}
            />
            {indicator === "avatar" && (
              <div className="account-avatar" aria-hidden="true">
                {accountInitial(emailByAccount.get(m.account_id) ?? m.from)}
              </div>
            )}
            <div className="email-header">
              <span className="from">
                {indicator === "dot" && <span className="account-dot" aria-hidden="true" />}
                {m.from}
              </span>
              <span className="subject">{m.subject}</span>
            </div>
            <div className={`tldr ${m.tldr ? "ai" : "snippet"}`}>
              {m.tldr ?? m.snippet}
            </div>
          </div>
        );
      })}
      </div>
      {selected && (
        <EmailDetail message={selected} onClose={() => setSelected(null)} />
      )}
    </div>
  );
}

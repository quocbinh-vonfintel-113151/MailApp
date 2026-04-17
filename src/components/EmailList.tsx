import { useEffect, useState } from "react";
import { api, AccountScope, MessageSummary } from "../api";
import { EmailDetail } from "./EmailDetail";
import { accountColor, accountInitial, accountAlias } from "../accountColor";
import type { Indicator } from "./Settings";

type Props = {
  scope: AccountScope;
  label: string;
  version: number;
  indicator: Indicator;
};

export const MSG_DRAG_TYPE = "application/x-mailapp-msg";

export function EmailList({ scope, label, version, indicator }: Props) {
  const [messages, setMessages] = useState<MessageSummary[]>([]);
  const [selected, setSelected] = useState<MessageSummary | null>(null);

  useEffect(() => {
    setSelected(null);
    api.listMessages(scope, label).then(setMessages).catch(console.error);
  }, [scope, label, version]);

  if (selected) {
    return <EmailDetail message={selected} onBack={() => setSelected(null)} />;
  }

  if (messages.length === 0) {
    return (
      <p style={{ color: "var(--fg-muted)" }}>
        No messages in this tab yet. Once Gmail sync runs, they&apos;ll appear here.
      </p>
    );
  }

  return (
    <div className="email-list">
      {messages.map((m) => {
        const color = accountColor(m.account_id);
        return (
          <div
            key={`${m.account_id}-${m.id}`}
            className="email-row"
            style={{ ["--account-color" as string]: color }}
            draggable
            onDragStart={(e) => {
              e.dataTransfer.setData(
                MSG_DRAG_TYPE,
                JSON.stringify({ account_id: m.account_id, id: m.id }),
              );
              e.dataTransfer.effectAllowed = "move";
            }}
            onClick={() => setSelected(m)}
          >
            {indicator === "avatar" && (
              <div className="account-avatar" aria-hidden="true">
                {accountInitial(m.from)}
              </div>
            )}
            <div className="email-header">
              {indicator === "pill" && (
                <span className="account-pill">
                  <span className="account-pill-dot" />
                  {accountAlias(m.from)}
                </span>
              )}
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
  );
}

import { useEffect, useState } from "react";
import { api, AccountScope, MessageSummary } from "../api";
import { EmailDetail } from "./EmailDetail";

type Props = { scope: AccountScope; label: string };

export function EmailList({ scope, label }: Props) {
  const [messages, setMessages] = useState<MessageSummary[]>([]);
  const [selected, setSelected] = useState<MessageSummary | null>(null);

  useEffect(() => {
    setSelected(null);
    api.listMessages(scope, label).then(setMessages).catch(console.error);
  }, [scope, label]);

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
      {messages.map((m) => (
        <div key={`${m.account_id}-${m.id}`} className="email-row" onClick={() => setSelected(m)}>
          <div className="email-header">
            <span className="from">{m.from}</span>
            <span className="subject">{m.subject}</span>
          </div>
          <div className={`tldr ${m.tldr ? "ai" : "snippet"}`}>
            {m.tldr ?? m.snippet}
          </div>
        </div>
      ))}
    </div>
  );
}

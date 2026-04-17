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
          <div className="from">{m.from}</div>
          <div className="subject">{m.subject}</div>
          {m.tldr && <div className="tldr">{m.tldr}</div>}
        </div>
      ))}
    </div>
  );
}

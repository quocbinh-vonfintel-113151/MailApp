import { useEffect, useState } from "react";
import { MessageSummary } from "../api";

type View = "tldr" | "full";

type Props = { message: MessageSummary; onClose: () => void };

export function EmailDetail({ message, onClose }: Props) {
  const [view, setView] = useState<View>("tldr");

  // Reset to TL;DR whenever the user opens a different message.
  useEffect(() => {
    setView("tldr");
  }, [message.id, message.account_id]);

  const hasTldr = !!message.tldr;
  const showTldr = view === "tldr" && hasTldr;
  const body = showTldr ? message.tldr! : message.snippet;
  const label = showTldr ? "TL;DR" : "Message";

  return (
    <article className="email-detail-card">
      <header className="email-detail-header">
        <h2>{message.subject}</h2>
        <button
          className="detail-close"
          onClick={onClose}
          aria-label="Close"
          title="Close"
        >
          <span aria-hidden="true">×</span>
        </button>
      </header>
      <div className="email-detail-meta">
        From {message.from} · {new Date(message.received_at).toLocaleString()}
      </div>
      <div className="email-detail-body">
        <div className="detail-text">
          <div className="section-label">{label}</div>
          <p>{body}</p>
        </div>
        {hasTldr && (
          <button
            className="swap-btn"
            onClick={() => setView((v) => (v === "tldr" ? "full" : "tldr"))}
            title={showTldr ? "Show full message" : "Show TL;DR"}
          >
            <span aria-hidden="true">⇄</span>{" "}
            {showTldr ? "Full" : "TL;DR"}
          </button>
        )}
      </div>
    </article>
  );
}

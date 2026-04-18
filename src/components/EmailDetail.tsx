import { useEffect, useState } from "react";
import { MessageSummary } from "../api";

type View = "tldr" | "full";

const VIEW_STORAGE_KEY = "mailapp:detail-view";

function loadView(): View {
  return localStorage.getItem(VIEW_STORAGE_KEY) === "full" ? "full" : "tldr";
}

type Props = {
  message: MessageSummary;
  onClose: () => void;
  expanded: boolean;
  onToggleExpand: () => void;
};

export function EmailDetail({ message, onClose, expanded, onToggleExpand }: Props) {
  const [view, setView] = useState<View>(loadView);

  useEffect(() => {
    localStorage.setItem(VIEW_STORAGE_KEY, view);
  }, [view]);

  const hasTldr = !!message.tldr;
  // If the user's sticky choice is "full" but the message has no TL;DR,
  // the swap button is hidden and we still render the Message body.
  const showTldr = view === "tldr" && hasTldr;
  const body = showTldr ? message.tldr! : message.snippet;
  const label = showTldr ? "TL;DR" : "Message";

  return (
    <article className={`email-detail-card ${expanded ? "expanded" : ""}`}>
      <header className="email-detail-header">
        <h2>{message.subject}</h2>
        <button
          className="detail-expand"
          onClick={onToggleExpand}
          aria-label={expanded ? "Collapse" : "Expand to full"}
          title={expanded ? "Collapse" : "Expand to full"}
        >
          <span aria-hidden="true">{expanded ? "⌄" : "⌃"}</span>
        </button>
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

import { MessageSummary } from "../api";

type Props = { message: MessageSummary; onClose: () => void };

export function EmailDetail({ message, onClose }: Props) {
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
      {message.tldr && (
        <section className="detail-section">
          <h3>TL;DR</h3>
          <p>{message.tldr}</p>
        </section>
      )}
      <section className="detail-section">
        <h3>Message</h3>
        <p>{message.snippet}</p>
      </section>
    </article>
  );
}

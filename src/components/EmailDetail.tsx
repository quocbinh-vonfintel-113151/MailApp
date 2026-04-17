import { MessageSummary } from "../api";

type Props = { message: MessageSummary; onBack: () => void };

export function EmailDetail({ message, onBack }: Props) {
  return (
    <article className="email-detail">
      <button className="back-button" onClick={onBack} aria-label="Back">
        <span aria-hidden="true">←</span>
      </button>
      <h2 style={{ marginTop: 0 }}>{message.subject}</h2>
      <div style={{ color: "var(--fg-muted)", marginBottom: 12 }}>
        From {message.from} · {new Date(message.received_at).toLocaleString()}
      </div>
      {message.tldr && (
        <section style={{ marginBottom: 16 }}>
          <h3 style={{ fontSize: 13, textTransform: "uppercase", color: "var(--fg-muted)" }}>
            TL;DR
          </h3>
          <p>{message.tldr}</p>
        </section>
      )}
      <section>
        <h3 style={{ fontSize: 13, textTransform: "uppercase", color: "var(--fg-muted)" }}>
          Snippet
        </h3>
        <p>{message.snippet}</p>
      </section>
    </article>
  );
}

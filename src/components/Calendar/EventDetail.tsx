import { CalendarEvent } from "../../api";
import { KIND_LABEL } from "./EventChip";

type Props = { event: CalendarEvent | null };

export function EventDetail({ event }: Props) {
  if (!event) {
    return (
      <div className="event-detail" style={{ color: "var(--fg-muted)" }}>
        Click an event to see details.
      </div>
    );
  }

  const kindLabel = KIND_LABEL[event.kind];
  // Skip the status suffix when the kind label already tells you the same
  // thing (amazon_pending = "Amazon (pending)" + status "pending" = dupe).
  const isAmazon = event.kind.startsWith("amazon_");
  const showStatus = event.status && !isAmazon;
  const meta =
    `${kindLabel} · ${event.date}` +
    (showStatus ? ` · ${event.status}` : "");

  return (
    <div className="event-detail">
      <header className="event-detail-head">
        <div className="title">{event.title}</div>
        <div className="meta">{meta}</div>
      </header>
      {event.location && <div className="event-location">Location: {event.location}</div>}
      {event.description && <p className="event-description">{event.description}</p>}
    </div>
  );
}

import { CalendarEvent } from "../../api";
import { KIND_LABEL } from "./EventChip";

type Props = { event: CalendarEvent | null };

export function EventDetail({ event }: Props) {
  if (!event) {
    return (
      <div className="event-detail" style={{ color: "var(--fg-muted)" }}>
        Hover or click an event to see details.
      </div>
    );
  }
  return (
    <div className="event-detail">
      <div className="title">{event.title}</div>
      <div style={{ color: "var(--fg-muted)", marginBottom: 6 }}>
        {KIND_LABEL[event.kind]} · {event.date}
        {event.status ? ` · ${event.status}` : ""}
      </div>
      {event.location && <div>Location: {event.location}</div>}
      {event.description && <p style={{ marginTop: 8 }}>{event.description}</p>}
    </div>
  );
}

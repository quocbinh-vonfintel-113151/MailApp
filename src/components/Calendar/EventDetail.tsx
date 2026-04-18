import { CalendarEvent } from "../../api";
import { KIND_LABEL } from "./EventChip";

type Props = { event: CalendarEvent | null };

const MONTHS_LONG = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
];

/**
 * For a delivered Amazon order, the description is written as
 * "Ordered on YYYY-MM-DD · Delivered on YYYY-MM-DD[\nOrder ...]".
 * Pull the two dates back out so we can render a tight one-line summary.
 */
function parseDeliveredRange(description: string | null): { start: Date; end: Date } | null {
  if (!description) return null;
  const m = description.match(
    /Ordered on (\d{4}-\d{2}-\d{2}) · Delivered on (\d{4}-\d{2}-\d{2})/,
  );
  if (!m) return null;
  return {
    start: new Date(m[1] + "T00:00:00"),
    end: new Date(m[2] + "T00:00:00"),
  };
}

function formatRange(start: Date, end: Date): string {
  const sameMonth = start.getMonth() === end.getMonth();
  const startMonth = MONTHS_LONG[start.getMonth()];
  const endMonth = MONTHS_LONG[end.getMonth()];
  if (sameMonth) {
    if (start.getDate() === end.getDate()) {
      return `${startMonth} ${start.getDate()}`;
    }
    return `${startMonth} ${start.getDate()}\u2013${end.getDate()}`;
  }
  return `${startMonth} ${start.getDate()} \u2013 ${endMonth} ${end.getDate()}`;
}

export function EventDetail({ event }: Props) {
  if (!event) {
    return (
      <div className="event-detail" style={{ color: "var(--fg-muted)" }}>
        Click an event to see details.
      </div>
    );
  }

  // Compact delivered-order card: one line, no title, no divider.
  if (event.kind === "amazon_delivered") {
    const range = parseDeliveredRange(event.description);
    const rangeText = range
      ? formatRange(range.start, range.end)
      : new Date(event.date + "T00:00:00").toLocaleDateString(undefined, {
          month: "long",
          day: "numeric",
        });
    return (
      <div className="event-detail event-detail-compact">
        <span className="compact-when">{rangeText}</span>
        <span className="compact-sep">·</span>
        <span className="compact-item">{event.title}</span>
        <span className="compact-kind">Amazon Completed</span>
      </div>
    );
  }

  const kindLabel = KIND_LABEL[event.kind];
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

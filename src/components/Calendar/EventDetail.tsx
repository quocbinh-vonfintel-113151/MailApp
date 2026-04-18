import { CalendarEvent } from "../../api";
import { KIND_LABEL } from "./EventChip";

type Props = { event: CalendarEvent | null };

const MONTHS_LONG = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
];

function parseDate(iso: string): Date {
  return new Date(iso + "T00:00:00");
}

function formatDay(d: Date): string {
  return `${MONTHS_LONG[d.getMonth()]} ${d.getDate()}`;
}

function formatRange(start: Date, end: Date): string {
  const sameMonth = start.getMonth() === end.getMonth();
  const startMonth = MONTHS_LONG[start.getMonth()];
  const endMonth = MONTHS_LONG[end.getMonth()];
  if (sameMonth) {
    if (start.getDate() === end.getDate()) return `${startMonth} ${start.getDate()}`;
    return `${startMonth} ${start.getDate()}\u2013${end.getDate()}`;
  }
  return `${startMonth} ${start.getDate()} \u2013 ${endMonth} ${end.getDate()}`;
}

/** Delivered: description contains "Ordered on X · Delivered on Y". */
function parseDeliveredRange(description: string | null): { start: Date; end: Date } | null {
  if (!description) return null;
  const m = description.match(
    /Ordered on (\d{4}-\d{2}-\d{2}) · Delivered on (\d{4}-\d{2}-\d{2})/,
  );
  if (!m) return null;
  return { start: parseDate(m[1]), end: parseDate(m[2]) };
}

/** Pending: description may contain "Estimated arrival: YYYY-MM-DD". */
function parseEstimatedArrival(description: string | null): Date | null {
  if (!description) return null;
  const m = description.match(/Estimated arrival: (\d{4}-\d{2}-\d{2})/);
  return m ? parseDate(m[1]) : null;
}

/** Amazon events: description may contain "Category: <short product name>". */
function parseCategory(description: string | null): string | null {
  if (!description) return null;
  const m = description.match(/Category:\s*([^\n]+)/);
  return m ? m[1].trim() : null;
}

/** "Amazon Completed" / "Amazon Pending" / "Ticket" — title-cased kind. */
function kindTag(kind: CalendarEvent["kind"]): string {
  if (kind === "amazon_delivered") return "Amazon Completed";
  if (kind === "amazon_pending") return "Amazon Pending";
  if (kind === "amazon_arriving") return "Amazon Arriving";
  if (kind === "bill_due") return "Bill Due";
  return KIND_LABEL[kind];
}

export function EventDetail({ event }: Props) {
  if (!event) {
    return (
      <div className="event-detail" style={{ color: "var(--fg-muted)" }}>
        Click an event to see details.
      </div>
    );
  }

  // Compute a left-hand "when" label. amazon_delivered gets a range; every
  // other kind gets a single formatted date.
  let whenText: string;
  let extra: string | null = null;
  if (event.kind === "amazon_delivered") {
    const range = parseDeliveredRange(event.description);
    whenText = range ? formatRange(range.start, range.end) : formatDay(parseDate(event.date));
  } else {
    whenText = formatDay(parseDate(event.date));
    if (event.kind === "amazon_pending") {
      const est = parseEstimatedArrival(event.description);
      if (est) extra = `Est. ${formatDay(est)}`;
    }
  }

  const category = event.kind.startsWith("amazon_")
    ? parseCategory(event.description)
    : null;

  return (
    <div className="event-detail event-detail-compact">
      <span className="compact-when">{whenText}</span>
      <span className="compact-sep">·</span>
      <span className="compact-item">{event.title}</span>
      {category && (
        <>
          <span className="compact-sep">—</span>
          <span className="compact-category">{category}</span>
        </>
      )}
      {extra && <span className="compact-extra">{extra}</span>}
      <span className="compact-kind">{kindTag(event.kind)}</span>
    </div>
  );
}

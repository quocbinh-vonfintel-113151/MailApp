import { api, CalendarEvent } from "../../api";
import { KIND_LABEL } from "./EventChip";

type Props = {
  event: CalendarEvent | null;
  onDelivered?: () => void;
  /** Fires when the user clicks Edit on the compact detail bar. The
   *  parent should swap the right rail to the AddEventForm in edit
   *  mode, prefilled from this event. */
  onEdit?: (e: CalendarEvent) => void;
};

const MONTHS_LONG = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
];

const WEEKDAYS_SHORT = [
  "Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat",
];

function parseDate(iso: string): Date {
  return new Date(iso + "T00:00:00");
}

function formatDay(d: Date): string {
  return `${WEEKDAYS_SHORT[d.getDay()]} ${MONTHS_LONG[d.getMonth()]} ${d.getDate()}`;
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


/** Amazon events: description may contain "Category: <short product name>". */
function parseCategory(description: string | null): string | null {
  if (!description) return null;
  const m = description.match(/Category:\s*([^\n]+)/);
  return m ? m[1].trim() : null;
}

/** LLM-extracted events may contain "Time: 7:30 PM PDT" on its own line.
 *  For older events extracted before that convention landed, fall back
 *  to scanning the prose for common time phrasings ("Doors open at 9:30
 *  PM PDT", "Showtime 8:00 PM", "at 7:30pm"). */
function parseTime(description: string | null): string | null {
  if (!description) return null;
  const structured = description.match(/Time:\s*([^\n]+)/i);
  if (structured) return structured[1].trim();
  // Fallback: grab H:MM AM/PM [TZ] anywhere in the description.
  const loose = description.match(
    /\b(\d{1,2}:\d{2}\s*(?:am|pm|AM|PM)(?:\s+[A-Z]{2,4})?)/,
  );
  return loose ? loose[1].replace(/\s+/g, " ").trim() : null;
}

/** Strip trailing US ZIP codes from a location so the bar reads as
 *  "Los Globos" rather than "Los Globos, 90026". Also trims a trailing
 *  ", USA" / ", United States" if the LLM tacked one on. */
function cleanLocation(loc: string | null): string | null {
  if (!loc) return null;
  return loc
    .replace(/,\s*\d{5}(?:-\d{4})?\s*$/, "")
    .replace(/,\s*(USA|United States)\s*$/i, "")
    .trim() || null;
}

/** Strip the structured Time:/Category: lines so the remaining prose (the
 *  1-2 sentence summary) can be shown separately. */
function plainSummary(description: string | null): string | null {
  if (!description) return null;
  const lines = description
    .split("\n")
    .map((l) => l.trim())
    .filter(
      (l) =>
        l.length > 0 &&
        !/^Time:\s*/i.test(l) &&
        !/^Category:\s*/i.test(l) &&
        !/^Ordered on .*· Delivered on /i.test(l) &&
        !/^Order\s+\d[\d-]+/i.test(l),
    );
  return lines.length > 0 ? lines.join(" ") : null;
}

/** "Amazon Completed" / "Amazon Pending" / "Ticket" — title-cased kind. */
function kindTag(kind: CalendarEvent["kind"]): string {
  if (kind === "amazon_delivered") return "Amazon Completed";
  if (kind === "amazon_pending") return "Amazon Pending";
  if (kind === "amazon_arriving") return "Amazon Arriving";
  if (kind === "bill_due") return "Bill Due";
  if (kind === "dinner") return "Dinner";
  if (kind === "hangout") return "Hangout";
  return KIND_LABEL[kind];
}

export function EventDetail({ event, onDelivered, onEdit }: Props) {
  if (!event) {
    return (
      <div className="event-detail" style={{ color: "var(--fg-muted)" }}>
        Click an event to see details.
      </div>
    );
  }

  // Compute a left-hand "when" label. amazon_delivered gets a range; every
  // other kind gets a single formatted date. The estimated-arrival
  // "Est. <date>" chip for pending orders is intentionally omitted --
  // the same information is already surfaced by the hollow arriving
  // dot + Upcoming rail entry on that date.
  let whenText: string;
  if (event.kind === "amazon_delivered") {
    const range = parseDeliveredRange(event.description);
    whenText = range ? formatRange(range.start, range.end) : formatDay(parseDate(event.date));
  } else {
    whenText = formatDay(parseDate(event.date));
  }

  const category = event.kind.startsWith("amazon_")
    ? parseCategory(event.description)
    : null;

  const time = !event.kind.startsWith("amazon_")
    ? parseTime(event.description)
    : null;

  // For non-Amazon events (tickets, appointments, flights, etc.) we
  // assemble a terse sentence from structured fields instead of showing
  // the LLM's prose summary, which tends to pad things like "General
  // Admit event at X on Y" verbatim. Falls back to the cleaned-up
  // description if we lack enough pieces.
  //
  // Shape: "@ {location} · {time}"  — the whenText at the start of the
  // bar already carries "Sat May 9", so restating the date here would
  // be redundant.
  let summary: string | null = null;
  if (!event.kind.startsWith("amazon_")) {
    const loc = cleanLocation(event.location);
    const parts: string[] = [];
    if (loc) parts.push(`@ ${loc}`);
    if (time) parts.push(time);
    const built = parts.join(" · ");
    // If we have neither location nor time, fall back to the cleaned-up
    // LLM prose so the bar isn't bare.
    summary = built || plainSummary(event.description);
  }

  const canMarkDelivered =
    event.kind === "amazon_pending" || event.kind === "amazon_arriving";

  async function handleMarkDelivered() {
    try {
      await api.markEventDelivered(event!.id);
      onDelivered?.();
    } catch (e) {
      console.error(e);
      alert(`Failed to mark delivered: ${e}`);
    }
  }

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
      {summary && (
        <>
          <span className="compact-sep">—</span>
          <span className="compact-summary">{summary}</span>
        </>
      )}
      <span className="compact-kind">{kindTag(event.kind)}</span>
      {onEdit && (
        <button
          className="compact-edit"
          onClick={() => onEdit(event)}
          title="Edit this event"
          aria-label="Edit this event"
        >
          Edit
        </button>
      )}
      {canMarkDelivered && (
        <button
          className="compact-check"
          onClick={handleMarkDelivered}
          title="Mark delivered"
          aria-label="Mark delivered"
        >
          ✓
        </button>
      )}
    </div>
  );
}

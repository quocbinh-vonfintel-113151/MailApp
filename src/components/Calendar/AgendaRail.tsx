import { CalendarEvent } from "../../api";
import { KIND_COLOR, KIND_LABEL } from "./EventChip";

type Props = {
  events: CalendarEvent[];
  selectedId: number | null;
  onSelect: (e: CalendarEvent) => void;
};

const MONTHS = [
  "Jan", "Feb", "Mar", "Apr", "May", "Jun",
  "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

function shortDate(isoDate: string): string {
  const dt = new Date(isoDate + "T00:00:00");
  return `${MONTHS[dt.getMonth()]} ${dt.getDate()}`;
}

export function AgendaRail({ events, selectedId, onSelect }: Props) {
  // Drop anything before today -- the rail is "Upcoming", not a history log.
  const today = new Date();
  const todayStr = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;

  // Pending orders get strikethrough if a delivered (completed) event exists
  // for the same item -- means Amazon told us it's already in hand even
  // though the pending row is still on the calendar as a separate record.
  const deliveredTitles = new Set(
    events
      .filter((e) => e.kind === "amazon_delivered")
      .map((e) => e.title.trim().toLowerCase()),
  );

  // Future events stay; past events normally drop out, but Amazon pending
  // orders stick around until they're upgraded to delivered or expire --
  // we don't want an in-flight package disappearing just because its
  // estimated-arrival date has slipped past today.
  const sorted = [...events]
    .filter(
      (e) =>
        e.date >= todayStr ||
        e.kind === "amazon_pending" ||
        e.kind === "amazon_arriving",
    )
    .sort((a, b) => a.date.localeCompare(b.date));

  if (sorted.length === 0) {
    return <div className="rail-empty">Nothing upcoming.</div>;
  }

  return (
    <div className="agenda-rail">
      {sorted.map((e) => {
        const isAmazon = e.kind.startsWith("amazon_");
        const dateLine = isAmazon
          ? `${shortDate(e.date)} · ${KIND_LABEL[e.kind]}`
          : shortDate(e.date);
        const completed =
          e.kind === "amazon_pending" &&
          deliveredTitles.has(e.title.trim().toLowerCase());
        return (
          <div
            key={e.id}
            className={[
              "rail-row",
              e.id === selectedId ? "selected" : "",
              completed ? "completed" : "",
            ].join(" ")}
            onClick={() => onSelect(e)}
          >
            <span
              className={`rail-dot ${e.kind === "amazon_arriving" ? "hollow" : ""}`}
              style={{ background: KIND_COLOR[e.kind] }}
              aria-hidden="true"
            />
            <div className="rail-body">
              <div className="rail-date">{dateLine}</div>
              <div className="rail-title">{e.title}</div>
            </div>
          </div>
        );
      })}
    </div>
  );
}

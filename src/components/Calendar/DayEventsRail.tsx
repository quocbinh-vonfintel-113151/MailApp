import { CalendarEvent } from "../../api";
import { KIND_COLOR, KIND_LABEL } from "./EventChip";

type Props = {
  events: CalendarEvent[];
  isoDate: string;
  selectedIds: Set<number>;
  onSelect: (e: CalendarEvent) => void;
};

const MONTHS = [
  "Jan", "Feb", "Mar", "Apr", "May", "Jun",
  "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

function shortDate(iso: string): string {
  const d = new Date(iso + "T00:00:00");
  return `${MONTHS[d.getMonth()]} ${d.getDate()}`;
}

/** Rail content filtered to a single day. Used for "past events" and
 *  any other explicit day focus; mirrors AgendaRail's row styling. */
export function DayEventsRail({ events, isoDate, selectedIds, onSelect }: Props) {
  const rows = events
    .filter((e) => e.date === isoDate)
    .sort((a, b) => a.id - b.id);

  if (rows.length === 0) {
    return <div className="rail-empty">Nothing on {shortDate(isoDate)}.</div>;
  }

  return (
    <div className="agenda-rail">
      {rows.map((e) => {
        const isAmazon = e.kind.startsWith("amazon_");
        const dateLine = isAmazon
          ? `${shortDate(e.date)} · ${KIND_LABEL[e.kind]}`
          : `${shortDate(e.date)} · ${KIND_LABEL[e.kind]}`;
        return (
          <div
            key={e.id}
            className={[
              "rail-row",
              selectedIds.has(e.id) ? "selected" : "",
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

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
  const sorted = [...events].sort((a, b) => a.date.localeCompare(b.date));

  if (sorted.length === 0) {
    return (
      <div className="rail-empty">No events this month.</div>
    );
  }

  return (
    <div className="agenda-rail">
      {sorted.map((e) => {
        const isAmazon = e.kind.startsWith("amazon_");
        // Amazon moves the source + status up to the date line so line 2
        // is left entirely for the item name.
        const dateLine = isAmazon
          ? `${shortDate(e.date)} · ${KIND_LABEL[e.kind]}`
          : shortDate(e.date);
        return (
          <div
            key={e.id}
            className={`rail-row ${e.id === selectedId ? "selected" : ""}`}
            onClick={() => onSelect(e)}
          >
            <span
              className="rail-dot"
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

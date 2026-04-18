import { CalendarEvent } from "../../api";
import { KIND_COLOR, KIND_LABEL } from "./EventChip";

type Props = {
  events: CalendarEvent[];
  selectedId: number | null;
  onSelect: (e: CalendarEvent) => void;
};

const DOW = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS = [
  "Jan", "Feb", "Mar", "Apr", "May", "Jun",
  "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

export function AgendaList({ events, selectedId, onSelect }: Props) {
  // Group by YYYY-MM-DD (event.date is already that shape)
  const byDay = new Map<string, CalendarEvent[]>();
  for (const e of events) {
    const list = byDay.get(e.date) ?? [];
    list.push(e);
    byDay.set(e.date, list);
  }
  const days = Array.from(byDay.keys()).sort();

  if (days.length === 0) {
    return (
      <p style={{ color: "var(--fg-muted)", fontSize: 13, margin: "12px 0" }}>
        No events this month.
      </p>
    );
  }

  return (
    <div className="agenda-list">
      {days.map((d) => {
        const dt = new Date(d + "T00:00:00");
        const dayEvents = byDay.get(d)!;
        return (
          <div key={d} className="day-group">
            <div className="day-head">
              <span className="dow">{DOW[dt.getDay()]}</span>
              <span className="d-num">
                {MONTHS[dt.getMonth()]} {dt.getDate()}
              </span>
            </div>
            {dayEvents.map((e) => {
              const isAmazon = e.kind.startsWith("amazon_");
              const displayTitle = isAmazon ? `Amazon · ${e.title}` : e.title;
              return (
                <div
                  key={e.id}
                  className={`agenda-row ${e.id === selectedId ? "selected" : ""}`}
                  onClick={() => onSelect(e)}
                >
                  <span
                    className="agenda-dot"
                    style={{ background: KIND_COLOR[e.kind] }}
                    aria-hidden="true"
                  />
                  <span className="agenda-title">{displayTitle}</span>
                  <span className="agenda-kind">{KIND_LABEL[e.kind]}</span>
                </div>
              );
            })}
          </div>
        );
      })}
    </div>
  );
}

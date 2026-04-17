import { CalendarEvent } from "../../api";
import { EventChip } from "./EventChip";

type Props = {
  year: number;
  month: number; // 1-12
  events: CalendarEvent[];
  selectedId: number | null;
  onSelect: (e: CalendarEvent) => void;
};

export function CalendarGrid({ year, month, events, selectedId, onSelect }: Props) {
  const firstOfMonth = new Date(year, month - 1, 1);
  const startWeekday = firstOfMonth.getDay(); // 0 = Sunday
  const daysInMonth = new Date(year, month, 0).getDate();

  const eventsByDay = new Map<number, CalendarEvent[]>();
  for (const e of events) {
    const day = Number(e.date.slice(8, 10));
    const list = eventsByDay.get(day) ?? [];
    list.push(e);
    eventsByDay.set(day, list);
  }

  const cells: { key: string; day: number | null }[] = [];
  for (let i = 0; i < startWeekday; i++) cells.push({ key: `pad-${i}`, day: null });
  for (let d = 1; d <= daysInMonth; d++) cells.push({ key: `d-${d}`, day: d });

  return (
    <div className="calendar-grid">
      {cells.map((c) => (
        <div key={c.key} className="cal-day">
          {c.day !== null && (
            <>
              <div className="date-num">{c.day}</div>
              {(eventsByDay.get(c.day) ?? []).slice(0, 3).map((e) => (
                <EventChip
                  key={e.id}
                  event={e}
                  selected={e.id === selectedId}
                  onClick={() => onSelect(e)}
                />
              ))}
              {(eventsByDay.get(c.day)?.length ?? 0) > 3 && (
                <div style={{ fontSize: 10, color: "var(--fg-muted)" }}>
                  +{(eventsByDay.get(c.day)?.length ?? 0) - 3} more
                </div>
              )}
            </>
          )}
        </div>
      ))}
    </div>
  );
}

import { CalendarEvent, EventKind } from "../../api";
import { KIND_COLOR, KIND_LABEL, KIND_SHORT_LABEL } from "./EventChip";

type Props = {
  year: number;
  month: number;
  events: CalendarEvent[];
  selectedId: number | null;
  onSelect: (e: CalendarEvent) => void;
};

const DOW = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export function CalendarGrid({ year, month, events, selectedId, onSelect }: Props) {
  const firstOfMonth = new Date(year, month - 1, 1);
  const startWeekday = firstOfMonth.getDay();
  const daysInMonth = new Date(year, month, 0).getDate();

  const today = new Date();
  const isCurrentMonth =
    today.getFullYear() === year && today.getMonth() + 1 === month;
  const todayNum = today.getDate();

  const eventsByDay = new Map<number, CalendarEvent[]>();
  for (const e of events) {
    const day = Number(e.date.slice(8, 10));
    const list = eventsByDay.get(day) ?? [];
    list.push(e);
    eventsByDay.set(day, list);
  }

  const cells: { key: string; day: number | null; muted: boolean }[] = [];
  for (let i = 0; i < startWeekday; i++) cells.push({ key: `pad-${i}`, day: null, muted: true });
  for (let d = 1; d <= daysInMonth; d++) cells.push({ key: `d-${d}`, day: d, muted: false });
  // pad to complete the final row
  while (cells.length % 7 !== 0) cells.push({ key: `end-${cells.length}`, day: null, muted: true });

  return (
    <div className="cal-grid-full">
      <div className="cal-grid-dow">
        {DOW.map((d) => (
          <div key={d} className="cal-grid-dow-cell">
            {d}
          </div>
        ))}
      </div>
      <div className="cal-grid-days">
        {cells.map((c) => {
          if (c.day === null) {
            return <div key={c.key} className="cal-grid-day pad" />;
          }
          const isToday = isCurrentMonth && c.day === todayNum;
          const dayEvents = eventsByDay.get(c.day) ?? [];

          // Group by kind, preserving the first-seen order so the same day
          // always lists kinds the same way.
          const kindOrder: EventKind[] = [];
          const byKind = new Map<EventKind, CalendarEvent[]>();
          for (const e of dayEvents) {
            if (!byKind.has(e.kind)) kindOrder.push(e.kind);
            const arr = byKind.get(e.kind) ?? [];
            arr.push(e);
            byKind.set(e.kind, arr);
          }

          return (
            <div key={c.key} className="cal-grid-day">
              <div className={`cal-grid-num ${isToday ? "today" : ""}`}>{c.day}</div>
              {kindOrder.map((kind) => {
                const group = byKind.get(kind)!;
                const count = group.length;
                const isSelected = group.some((g) => g.id === selectedId);
                const tip =
                  count === 1
                    ? `${KIND_LABEL[kind]} · ${group[0].title}`
                    : `${count} × ${KIND_LABEL[kind]}:\n` +
                      group.map((g) => `• ${g.title}`).join("\n");
                return (
                  <div
                    key={kind}
                    className={`cal-chip grouped ${isSelected ? "selected" : ""}`}
                    style={{ background: KIND_COLOR[kind] }}
                    title={tip}
                    onClick={() => onSelect(group[0])}
                  >
                    <span className="cal-chip-label">{KIND_SHORT_LABEL[kind]}</span>
                    {count > 1 && <span className="cal-chip-count">{count}</span>}
                  </div>
                );
              })}
            </div>
          );
        })}
      </div>
    </div>
  );
}

import { CalendarEvent } from "../../api";

type Props = {
  year: number;
  month: number; // 1-12
  events: CalendarEvent[];
};

const DOW = ["S", "M", "T", "W", "T", "F", "S"];

export function MiniMonth({ year, month, events }: Props) {
  const firstOfMonth = new Date(year, month - 1, 1);
  const startWeekday = firstOfMonth.getDay();
  const daysInMonth = new Date(year, month, 0).getDate();

  const today = new Date();
  const isCurrentMonth =
    today.getFullYear() === year && today.getMonth() + 1 === month;
  const todayNum = today.getDate();

  const hasEvent = new Set<number>();
  for (const e of events) hasEvent.add(Number(e.date.slice(8, 10)));

  const cells: { key: string; day: number | null }[] = [];
  for (let i = 0; i < startWeekday; i++) cells.push({ key: `pad-${i}`, day: null });
  for (let d = 1; d <= daysInMonth; d++) cells.push({ key: `d-${d}`, day: d });

  return (
    <div className="mini-month">
      <div className="mini-dow">
        {DOW.map((d, i) => (
          <div key={i} className="mini-dow-cell">
            {d}
          </div>
        ))}
      </div>
      <div className="mini-grid">
        {cells.map((c) => {
          if (c.day === null) return <div key={c.key} className="mini-day pad" />;
          const isToday = isCurrentMonth && c.day === todayNum;
          const has = hasEvent.has(c.day);
          return (
            <div
              key={c.key}
              className={[
                "mini-day",
                isToday ? "today" : "",
                has ? "has-event" : "",
              ].join(" ")}
            >
              {c.day}
            </div>
          );
        })}
      </div>
    </div>
  );
}

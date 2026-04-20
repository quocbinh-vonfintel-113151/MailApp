import { CalendarEvent } from "../../api";
import { KIND_COLOR, KIND_LABEL } from "./EventChip";

type Props = {
  year: number;
  month: number;
  events: CalendarEvent[];
  /** Set of event ids to render as selected. Lets us highlight a
   *  pending/arriving pair together when the user picks one. */
  selectedIds: Set<number>;
  onSelect: (e: CalendarEvent) => void;
  /** Fires when the user clicks the empty area of a day cell. The cell
   *  enters a "focused" state and gets a + icon -- the rail reacts if
   *  the date is in the past. Clicking the same day toggles focus off. */
  onDayClick?: (isoDate: string) => void;
  /** Fires when the user clicks the + icon on a focused cell -- this is
   *  what actually opens the AddEventForm in the rail. */
  onAddClick?: (isoDate: string) => void;
  /** ISO date the user has focused for potential add/inspect. Renders a
   *  + icon on that cell; past dates also flip the rail to "Past events". */
  focusedDate?: string | null;
  /** ISO date the AddEventForm is currently open for. Cell gets a
   *  stronger outline so the user sees which day they're writing to. */
  addDate?: string | null;
};

const DOW = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export function CalendarGrid({
  year,
  month,
  events,
  selectedIds,
  onSelect,
  onDayClick,
  onAddClick,
  focusedDate,
  addDate,
}: Props) {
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
          const isoDate = `${year}-${String(month).padStart(2, "0")}-${String(c.day).padStart(2, "0")}`;
          const isAddTarget = addDate === isoDate;
          const isFocused = focusedDate === isoDate;

          return (
            <div
              key={c.key}
              className={[
                "cal-grid-day",
                isAddTarget ? "add-target" : "",
                isFocused ? "focused" : "",
                onDayClick ? "clickable" : "",
              ].join(" ")}
              onClick={() => onDayClick?.(isoDate)}
            >
              <div className={`cal-grid-num ${isToday ? "today" : ""}`}>{c.day}</div>
              {isFocused && onAddClick && (
                <button
                  className="cal-grid-add"
                  onClick={(ev) => {
                    ev.stopPropagation();
                    onAddClick(isoDate);
                  }}
                  title="Add event"
                  aria-label={`Add event on ${isoDate}`}
                >
                  <svg
                    viewBox="0 0 24 24"
                    aria-hidden="true"
                    focusable="false"
                  >
                    <path d="M16.5 3.5a2.12 2.12 0 0 1 3 3L7 19l-4 1 1-4 12.5-12.5Z" />
                  </svg>
                </button>
              )}
              {dayEvents.length > 0 && (
                <div className="cal-day-dots">
                  {dayEvents.map((e) => {
                    const isArriving = e.kind === "amazon_arriving";
                    return (
                      <span
                        key={e.id}
                        className={[
                          "cal-event-dot",
                          isArriving ? "hollow" : "",
                          selectedIds.has(e.id) ? "selected" : "",
                        ].join(" ")}
                        style={{ background: KIND_COLOR[e.kind] }}
                        title={`${KIND_LABEL[e.kind]} · ${e.title}`}
                        onClick={(ev) => {
                          ev.stopPropagation();
                          // Always select the dot the user clicked --
                          // the detail bar then reads back the right
                          // date (arrival day vs order day). The
                          // linked-pair highlight logic in CalendarView
                          // still lights up the sibling dot separately.
                          onSelect(e);
                        }}
                      />
                    );
                  })}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

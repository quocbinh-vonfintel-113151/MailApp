import { useEffect, useState } from "react";
import { api, AccountScope, CalendarEvent } from "../../api";
import { CalendarGrid } from "./CalendarGrid";
import { AgendaRail } from "./AgendaRail";
import { EventDetail } from "./EventDetail";

type Props = { scope: AccountScope };

export function CalendarView({ scope }: Props) {
  const today = new Date();
  const [year, setYear] = useState(today.getFullYear());
  const [month, setMonth] = useState(today.getMonth() + 1);
  const [events, setEvents] = useState<CalendarEvent[]>([]);
  const [selected, setSelected] = useState<CalendarEvent | null>(null);

  useEffect(() => {
    api.listEvents(scope, year, month).then(setEvents).catch(console.error);
  }, [scope, year, month]);

  function shift(delta: number) {
    const d = new Date(year, month - 1 + delta, 1);
    setYear(d.getFullYear());
    setMonth(d.getMonth() + 1);
    setSelected(null);
  }

  const monthLabel = new Date(year, month - 1, 1).toLocaleString(undefined, {
    month: "long",
    year: "numeric",
  });

  return (
    <div className="calendar">
      <header className="calendar-head">
        <button className="cal-nav" onClick={() => shift(-1)} aria-label="Previous month">
          ‹
        </button>
        <h2>{monthLabel}</h2>
        <button className="cal-nav" onClick={() => shift(1)} aria-label="Next month">
          ›
        </button>
      </header>
      <div className="calendar-grid-wrap">
        <CalendarGrid
          year={year}
          month={month}
          events={events}
          selectedId={selected?.id ?? null}
          onSelect={setSelected}
        />
      </div>
      <aside className="calendar-agenda-side">
        <div className="agenda-head">Upcoming</div>
        <AgendaRail events={events} selectedId={selected?.id ?? null} onSelect={setSelected} />
      </aside>
      <div className="calendar-detail-wrap">
        <EventDetail event={selected} />
      </div>
    </div>
  );
}

import { useEffect, useState } from "react";
import { api, Account, AccountScope, CalendarEvent } from "../../api";
import { CalendarGrid } from "./CalendarGrid";
import { AgendaRail } from "./AgendaRail";
import { DayEventsRail } from "./DayEventsRail";
import { EventDetail } from "./EventDetail";
import { AddEventForm } from "./AddEventForm";
import { findLinkedEvent } from "./linkedEvent";

type Props = { scope: AccountScope; accounts: Account[] };

function todayIso(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function CalendarView({ scope, accounts }: Props) {
  const today = new Date();
  const [year, setYear] = useState(today.getFullYear());
  const [month, setMonth] = useState(today.getMonth() + 1);
  const [events, setEvents] = useState<CalendarEvent[]>([]);
  const [selected, setSelected] = useState<CalendarEvent | null>(null);
  // Two-stage interaction:
  //   1. click a day  -> focusedDate (cell gets a + icon; past days flip
  //      the rail to "Past events" for that day)
  //   2. click the +  -> addDate (rail becomes the AddEventForm)
  const [focusedDate, setFocusedDate] = useState<string | null>(null);
  const [addDate, setAddDate] = useState<string | null>(null);
  const [editingEvent, setEditingEvent] = useState<CalendarEvent | null>(null);

  useEffect(() => {
    api.listEvents(scope, year, month).then(setEvents).catch(console.error);
  }, [scope, year, month]);

  function shift(delta: number) {
    const d = new Date(year, month - 1 + delta, 1);
    setYear(d.getFullYear());
    setMonth(d.getMonth() + 1);
    setSelected(null);
    setFocusedDate(null);
    setAddDate(null);
    setEditingEvent(null);
  }

  async function refreshEvents() {
    const next = await api.listEvents(scope, year, month);
    setEvents(next);
    return next;
  }

  // When a pending or arriving event is selected, its linked sibling
  // should highlight too -- they represent the same real-world order.
  // Returns a Set so CalendarGrid / AgendaRail can check membership in
  // O(1) without hand-threading two separate props.
  const selectedIds = (() => {
    if (!selected) return new Set<number>();
    const linked = findLinkedEvent(selected, events);
    return linked ? new Set([selected.id, linked.id]) : new Set([selected.id]);
  })();

  function handleDayClick(isoDate: string) {
    // Toggle focus: clicking the same focused cell again turns it off.
    setSelected(null);
    setEditingEvent(null);
    setAddDate(null);
    setFocusedDate((prev) => (prev === isoDate ? null : isoDate));
  }

  function handleAddClick(isoDate: string) {
    setSelected(null);
    setEditingEvent(null);
    setAddDate(isoDate);
  }

  // Pick a default account for manual events: the scoped one if set,
  // otherwise the first account. If there are no accounts linked, we
  // hide the add rail -- nothing to attach to.
  const defaultAccountId =
    scope.kind === "one"
      ? scope.value
      : accounts[0]?.id ?? 0;

  const monthLabel = new Date(year, month - 1, 1).toLocaleString(undefined, {
    month: "long",
    year: "numeric",
  });

  // Rail selection:
  //   addDate / editingEvent -> AddEventForm
  //   focusedDate < today    -> Past events on that day
  //   else                   -> Upcoming (default)
  const todayStr = todayIso();
  const railContent = (() => {
    if (editingEvent) {
      return (
        <AddEventForm
          date={editingEvent.date}
          defaultAccountId={editingEvent.account_id}
          editing={editingEvent}
          onSaved={async (ev) => {
            const next = await refreshEvents();
            const match = next.find((e) => e.id === ev.id) ?? ev;
            setSelected(match);
            setEditingEvent(null);
          }}
          onCancel={async () => {
            const next = await refreshEvents();
            const stillThere = next.find((e) => e.id === editingEvent.id);
            setSelected(stillThere ?? null);
            setEditingEvent(null);
          }}
        />
      );
    }
    if (addDate && defaultAccountId > 0) {
      return (
        <AddEventForm
          date={addDate}
          defaultAccountId={defaultAccountId}
          onSaved={async (ev) => {
            const next = await refreshEvents();
            const match = next.find((e) => e.id === ev.id) ?? ev;
            setSelected(match);
            setAddDate(null);
            setFocusedDate(null);
          }}
          onCancel={() => setAddDate(null)}
        />
      );
    }
    if (focusedDate && focusedDate < todayStr) {
      return (
        <>
          <div className="agenda-head">Past Events</div>
          <DayEventsRail
            events={events}
            isoDate={focusedDate}
            selectedIds={selectedIds}
            onSelect={(e) => setSelected(e)}
          />
        </>
      );
    }
    return (
      <>
        <div className="agenda-head">Upcoming</div>
        <AgendaRail
          events={events}
          selectedIds={selectedIds}
          onSelect={(e) => {
            setSelected(e);
            setFocusedDate(null);
          }}
        />
      </>
    );
  })();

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
          selectedIds={selectedIds}
          onSelect={(e) => {
            setSelected(e);
            setFocusedDate(null);
            setAddDate(null);
          }}
          onDayClick={handleDayClick}
          onAddClick={handleAddClick}
          focusedDate={focusedDate}
          addDate={addDate}
        />
      </div>
      <aside className="calendar-agenda-side">{railContent}</aside>
      <div className="calendar-detail-wrap">
        <EventDetail
          event={selected}
          onDelivered={async () => {
            const next = await refreshEvents();
            if (selected) {
              const refreshed = next.find((e) => e.id === selected.id);
              setSelected(refreshed ?? null);
            }
          }}
          onEdit={(e) => {
            setAddDate(null);
            setFocusedDate(null);
            setEditingEvent(e);
          }}
        />
      </div>
    </div>
  );
}

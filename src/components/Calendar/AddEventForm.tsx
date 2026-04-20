import { useState } from "react";
import { api, CalendarEvent, EventKind } from "../../api";

type Props = {
  /** Date of the grid cell the user clicked (create mode) OR the date
   *  of the event being edited. YYYY-MM-DD. */
  date: string;
  /** Account to attach a newly created event to. Ignored in edit mode
   *  (the existing event keeps its account). */
  defaultAccountId: number;
  /** When set, the form pre-fills from this event and Save updates it
   *  in place instead of inserting a new row. */
  editing?: CalendarEvent;
  onSaved: (ev: CalendarEvent) => void;
  onCancel: () => void;
};

const KIND_OPTIONS: { value: EventKind; label: string }[] = [
  { value: "ticket", label: "Ticket" },
  { value: "appointment", label: "Appointment" },
  { value: "dinner", label: "Dinner" },
  { value: "hangout", label: "Hangout" },
  { value: "bill_due", label: "Bill due" },
  { value: "other", label: "Other" },
];

const MONTHS_LONG = [
  "January", "February", "March", "April", "May", "June",
  "July", "August", "September", "October", "November", "December",
];

function prettyDate(iso: string): string {
  const d = new Date(iso + "T00:00:00");
  return `${MONTHS_LONG[d.getMonth()]} ${d.getDate()}`;
}

/** Convert a 24-hour "HH:MM" from <input type=time> to "H:MM AM/PM" so
 *  the description's Time: line reads the same as LLM-extracted events. */
function formatTime(t: string): string {
  if (!/^\d{2}:\d{2}$/.test(t)) return t;
  const [hStr, m] = t.split(":");
  const h = Number(hStr);
  const period = h >= 12 ? "PM" : "AM";
  const h12 = h === 0 ? 12 : h > 12 ? h - 12 : h;
  return `${h12}:${m} ${period}`;
}

/** Parse a display-format time ("9:30 PM PDT") back to HH:MM for the
 *  <input type=time>. Returns "" if we can't recover a 24-hour form. */
function toInputTime(pretty: string): string {
  const m = pretty.trim().match(/^(\d{1,2}):(\d{2})\s*(AM|PM)/i);
  if (!m) return "";
  let h = Number(m[1]);
  const mm = m[2];
  const period = m[3].toUpperCase();
  if (period === "PM" && h < 12) h += 12;
  if (period === "AM" && h === 12) h = 0;
  return `${String(h).padStart(2, "0")}:${mm}`;
}

/** Pull the Time: line out of a description so we can seed the input. */
function extractTimeLine(description: string | null | undefined): string {
  if (!description) return "";
  const m = description.match(/Time:\s*([^\n]+)/i);
  return m ? m[1].trim() : "";
}

/** Everything in the description that ISN'T a Time: / Category: / ordered-
 *  -delivered metadata line, so we can seed the Notes input when editing. */
function extractNotes(description: string | null | undefined): string {
  if (!description) return "";
  return description
    .split("\n")
    .map((l) => l.trim())
    .filter(
      (l) =>
        l.length > 0 &&
        !/^Time:\s*/i.test(l) &&
        !/^Category:\s*/i.test(l) &&
        !/^Ordered on .*· Delivered on /i.test(l) &&
        !/^Order\s+\d[\d-]+/i.test(l),
    )
    .join("\n");
}

export function AddEventForm({
  date,
  defaultAccountId,
  editing,
  onSaved,
  onCancel,
}: Props) {
  const [title, setTitle] = useState(editing?.title ?? "");
  const [time, setTime] = useState(
    editing ? toInputTime(extractTimeLine(editing.description)) : "",
  );
  const [kind, setKind] = useState<EventKind>(
    (editing?.kind as EventKind) ?? "appointment",
  );
  const [location, setLocation] = useState(editing?.location ?? "");
  // Notes are preserved round-trip (so edits don't lose an existing
  // description body) but we don't expose them in the form -- they're
  // an LLM-only concept for auto-extracted events.
  const [preservedNotes] = useState(
    editing ? extractNotes(editing.description) : "",
  );
  const [saving, setSaving] = useState(false);

  async function handleSave(e: React.FormEvent) {
    e.preventDefault();
    if (!title.trim()) return;
    setSaving(true);
    try {
      let saved: CalendarEvent;
      if (editing) {
        saved = await api.updateEvent({
          eventId: editing.id,
          kind,
          date,
          title: title.trim(),
          time: time ? formatTime(time) : undefined,
          location: location.trim() || undefined,
          notes: preservedNotes || undefined,
        });
      } else {
        saved = await api.createEvent({
          accountId: defaultAccountId,
          kind,
          date,
          title: title.trim(),
          time: time ? formatTime(time) : undefined,
          location: location.trim() || undefined,
          notes: undefined,
        });
      }
      onSaved(saved);
    } catch (err) {
      console.error(err);
      alert(`Failed to save event: ${err}`);
    } finally {
      setSaving(false);
    }
  }

  async function handleDelete() {
    if (!editing) return;
    if (!confirm("Delete this event?")) return;
    try {
      await api.deleteEvent(editing.id);
      onCancel();
    } catch (err) {
      console.error(err);
      alert(`Failed to delete event: ${err}`);
    }
  }

  return (
    <form className="add-event-form" onSubmit={handleSave}>
      <div className="add-event-head">
        <button
          type="button"
          className="add-event-back"
          onClick={onCancel}
          aria-label="Back to upcoming"
        >
          ← Upcoming
        </button>
        {editing && (
          <button
            type="button"
            className="add-event-delete"
            onClick={handleDelete}
            aria-label="Delete event"
            title="Delete this event"
          >
            Delete
          </button>
        )}
      </div>
      <div className="add-event-title-row">
        <div className="add-event-title">
          {editing ? `Edit · ${prettyDate(date)}` : `New on ${prettyDate(date)}`}
        </div>
        <button
          type="submit"
          className="add-event-check"
          disabled={saving || !title.trim()}
          title={editing ? "Save changes" : "Save"}
          aria-label={editing ? "Save changes" : "Save"}
        >
          ✓
        </button>
      </div>

      <label className="add-event-label">
        Title
        <input
          type="text"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          autoFocus
          required
        />
      </label>

      <label className="add-event-label">
        Time (optional)
        <input
          type="time"
          value={time}
          onChange={(e) => setTime(e.target.value)}
        />
      </label>

      <div className="add-event-label">
        Kind
        <div className="add-event-kinds">
          {KIND_OPTIONS.map((opt) => (
            <button
              key={opt.value}
              type="button"
              className={`add-event-kind ${kind === opt.value ? "active" : ""}`}
              onClick={() => setKind(opt.value)}
            >
              {opt.label}
            </button>
          ))}
        </div>
      </div>

      <label className="add-event-label">
        Location
        <input
          type="text"
          value={location}
          onChange={(e) => setLocation(e.target.value)}
          placeholder="optional"
        />
      </label>

    </form>
  );
}

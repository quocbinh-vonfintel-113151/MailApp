import { CalendarEvent, EventKind } from "../../api";

export const KIND_COLOR: Record<EventKind, string> = {
  ticket: "var(--k-ticket)",
  amazon_pending: "var(--k-amazon-pending)",
  amazon_arriving: "var(--k-amazon-arriving)",
  amazon_delivered: "var(--k-amazon-delivered)",
  appointment: "var(--k-appointment)",
  bill_due: "var(--k-bill-due)",
  dinner: "var(--k-dinner)",
  hangout: "var(--k-hangout)",
  other: "var(--k-other)",
};

export const KIND_LABEL: Record<EventKind, string> = {
  ticket: "Ticket",
  amazon_pending: "Amazon (pending)",
  amazon_arriving: "Amazon (arriving)",
  amazon_delivered: "Amazon (completed)",
  appointment: "Appointment",
  bill_due: "Bill due",
  dinner: "Dinner",
  hangout: "Hangout",
  other: "Other",
};

/** Shorter labels used in tight spots (calendar grid chips). */
export const KIND_SHORT_LABEL: Record<EventKind, string> = {
  ticket: "Ticket",
  amazon_pending: "Amazon",
  amazon_arriving: "Arriving",
  amazon_delivered: "Completed",
  appointment: "Appt",
  bill_due: "Bill",
  dinner: "Dinner",
  hangout: "Hangout",
  other: "Event",
};

type Props = {
  event: CalendarEvent;
  selected: boolean;
  onClick: () => void;
};

export function EventChip({ event, selected, onClick }: Props) {
  return (
    <div
      className="event-chip"
      style={{
        background: KIND_COLOR[event.kind],
        outline: selected ? "2px solid var(--fg)" : "none",
      }}
      title={event.title}
      onClick={onClick}
    >
      {event.title}
    </div>
  );
}

import { CalendarEvent } from "../../api";
import { KIND_COLOR, KIND_LABEL } from "./EventChip";

type Props = {
  events: CalendarEvent[];
  /** Event ids currently rendered as selected. A set so pending+arriving
   *  pairs can both highlight when the user picks one. */
  selectedIds: Set<number>;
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

/** Pull Amazon's order ID out of a description, or fall back to the
 *  lowercased/trimmed title as a weaker "same order" key. Matches the
 *  backend's extract_order_id contract. */
function orderKey(e: CalendarEvent): string {
  const m = e.description?.match(/\b(\d{3}-\d{7}-\d{7})\b/);
  return m ? m[1] : e.title.trim().toLowerCase();
}

export function AgendaRail({ events, selectedIds, onSelect }: Props) {
  // Drop anything before today -- the rail is "Upcoming", not a history log.
  const today = new Date();
  const todayStr = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, "0")}-${String(today.getDate()).padStart(2, "0")}`;

  // "Upcoming" is strictly forward-looking: only pending orders that
  // haven't been delivered yet, plus any other future event. If a
  // matching delivered record exists for an amazon_pending, drop the
  // pending row entirely -- no strikethrough, just gone.
  const deliveredTitles = new Set(
    events
      .filter((e) => e.kind === "amazon_delivered")
      .map((e) => e.title.trim().toLowerCase()),
  );

  // Once an order has a shipment/arriving event, the pending row is
  // redundant in Upcoming -- the user cares about the arrival date, not
  // the order day. Two concurrent orders of the same SKU are still
  // tracked separately because orderKey resolves to the unique Amazon
  // Order ID (114-NNNNNNN-NNNNNNN) extracted from the description.
  const arrivingKeys = new Set(
    events
      .filter((e) => e.kind === "amazon_arriving")
      .map(orderKey),
  );

  // Future events stay; past events normally drop out, but Amazon pending
  // orders stick around until they're upgraded to delivered or expire --
  // we don't want an in-flight package disappearing just because its
  // estimated-arrival date has slipped past today. Exclude anything
  // already marked delivered (via a sibling delivered record).
  const sorted = [...events]
    .filter((e) => {
      const isAmazonInFlight =
        e.kind === "amazon_pending" || e.kind === "amazon_arriving";
      if (isAmazonInFlight && deliveredTitles.has(e.title.trim().toLowerCase())) {
        return false;
      }
      // If this pending row has an arriving sibling, hide the pending;
      // the arriving row represents the same order and carries the
      // more useful date (the ETA).
      if (e.kind === "amazon_pending" && arrivingKeys.has(orderKey(e))) {
        return false;
      }
      return e.date >= todayStr || isAmazonInFlight;
    })
    .sort((a, b) => a.date.localeCompare(b.date));

  if (sorted.length === 0) {
    return <div className="rail-empty">Nothing upcoming.</div>;
  }

  return (
    <div className="agenda-rail">
      {sorted.map((e) => {
        const isAmazon = e.kind.startsWith("amazon_");
        const dateLine = isAmazon
          ? `${shortDate(e.date)} · ${KIND_LABEL[e.kind]}`
          : shortDate(e.date);
        return (
          <div
            key={e.id}
            className={[
              "rail-row",
              selectedIds.has(e.id) ? "selected" : "",
            ].join(" ")}
            onClick={() => onSelect(e)}
          >
            <span
              className={`rail-dot ${e.kind === "amazon_arriving" ? "hollow" : ""}`}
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

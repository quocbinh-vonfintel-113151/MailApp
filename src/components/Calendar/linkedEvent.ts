import { CalendarEvent } from "../../api";

/** Pull the Amazon Order ID out of a description if present. */
function extractOid(desc?: string | null): string | null {
  return desc?.match(/\b(\d{3}-\d{7}-\d{7})\b/)?.[1] ?? null;
}

/** Legacy-row heuristic: "Ordered: 3 'X'" vs "Shipped: 3 'X'" carries the
 *  quantity as a leading integer. Pairs at qty 1 and qty 3 are distinct
 *  orders of the same SKU and should not collapse. Returns 1 when no
 *  explicit quantity is present. */
function extractQty(desc?: string | null): number {
  const m = desc?.match(
    /^\s*(?:Ordered|Shipped|Arriving|Delivered):\s*(\d+)\s+["\u201C]/i,
  );
  return m ? parseInt(m[1], 10) : 1;
}

/** Find the linked pending/arriving sibling for a given event. Returns
 *  undefined if the event isn't an Amazon in-flight event OR no sibling
 *  exists. Match priority: Order ID → title+qty → title alone. */
export function findLinkedEvent(
  event: CalendarEvent | null,
  all: CalendarEvent[],
): CalendarEvent | undefined {
  if (!event) return undefined;
  const sourceKind = event.kind;
  const targetKind =
    sourceKind === "amazon_pending"
      ? "amazon_arriving"
      : sourceKind === "amazon_arriving"
        ? "amazon_pending"
        : null;
  if (!targetKind) return undefined;

  const oid = extractOid(event.description);
  const qty = extractQty(event.description);
  const lowerTitle = event.title.trim().toLowerCase();

  if (oid) {
    const byOid = all.find(
      (x) => x.kind === targetKind && x.description?.includes(oid),
    );
    if (byOid) return byOid;
  }

  const byTitleQty = all.find(
    (x) =>
      x.kind === targetKind &&
      x.title.trim().toLowerCase() === lowerTitle &&
      extractQty(x.description) === qty,
  );
  if (byTitleQty) return byTitleQty;

  return all.find(
    (x) =>
      x.kind === targetKind && x.title.trim().toLowerCase() === lowerTitle,
  );
}

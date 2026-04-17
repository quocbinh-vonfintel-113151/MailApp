import { EventKind } from "../../api";
import { KIND_COLOR, KIND_LABEL } from "./EventChip";

const ORDER: EventKind[] = [
  "ticket",
  "amazon_pending",
  "amazon_delivered",
  "appointment",
  "bill_due",
  "other",
];

export function LegendPanel() {
  return (
    <div className="legend-panel">
      <div style={{ fontSize: 12, textTransform: "uppercase", color: "var(--fg-muted)" }}>
        Legend
      </div>
      {ORDER.map((k) => (
        <div key={k} className="legend-row">
          <div className="legend-swatch" style={{ background: KIND_COLOR[k] }} />
          <span>{KIND_LABEL[k]}</span>
        </div>
      ))}
    </div>
  );
}

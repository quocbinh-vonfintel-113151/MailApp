import { useEffect, useRef, useState } from "react";
import { api, MessageSummary } from "../api";

type View = "tldr" | "full";

const VIEW_STORAGE_KEY = "mailapp:detail-view";
const HEIGHT_STORAGE_KEY = "mailapp:email-detail-height";
const MIN_HEIGHT = 180;
const DEFAULT_HEIGHT = 260;

function loadView(): View {
  return localStorage.getItem(VIEW_STORAGE_KEY) === "full" ? "full" : "tldr";
}

function clampHeight(h: number): number {
  const maxH = Math.max(MIN_HEIGHT + 20, window.innerHeight * 0.8);
  return Math.max(MIN_HEIGHT, Math.min(maxH, h));
}

function loadHeight(): number {
  const raw = localStorage.getItem(HEIGHT_STORAGE_KEY);
  const n = raw == null ? DEFAULT_HEIGHT : parseInt(raw, 10);
  return clampHeight(Number.isFinite(n) ? n : DEFAULT_HEIGHT);
}

type Props = {
  message: MessageSummary;
  onClose: () => void;
  /** Called with the freshly generated TL;DR after a successful
   *  "Refresh TL;DR" click. Parent updates its message state so the
   *  list row + this card both re-render with the new text. */
  onTldrRefreshed?: (tldr: string) => void;
};

export function EmailDetail({ message, onClose, onTldrRefreshed }: Props) {
  const [view, setView] = useState<View>(loadView);
  const [height, setHeight] = useState<number>(loadHeight);
  const [dragging, setDragging] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  // Track the current height in a ref so the mousemove handler doesn't
  // need to re-bind on every state update (it always reads the latest
  // value for persisting on mouseup).
  const heightRef = useRef(height);
  useEffect(() => {
    heightRef.current = height;
  }, [height]);

  useEffect(() => {
    localStorage.setItem(VIEW_STORAGE_KEY, view);
  }, [view]);

  // If the window resizes to something smaller, re-clamp so the card
  // doesn't cover the whole app.
  useEffect(() => {
    function onResize() {
      setHeight((h) => clampHeight(h));
    }
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  function onGripMouseDown(e: React.MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    const startY = e.clientY;
    const startH = height;
    setDragging(true);
    // Suppress text selection and pin the cursor globally while the
    // drag is live (matches the lasso-selection pattern in
    // EmailList.tsx).
    const prevUserSelect = document.body.style.userSelect;
    const prevCursor = document.body.style.cursor;
    document.body.style.userSelect = "none";
    document.body.style.cursor = "ns-resize";

    const onMove = (ev: MouseEvent) => {
      // Growing the card means adding height as the mouse moves UP.
      const next = clampHeight(startH + (startY - ev.clientY));
      setHeight(next);
    };
    const onUp = () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      document.body.style.userSelect = prevUserSelect;
      document.body.style.cursor = prevCursor;
      setDragging(false);
      localStorage.setItem(HEIGHT_STORAGE_KEY, String(heightRef.current));
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  async function onRefreshTldr() {
    if (refreshing) return;
    setRefreshing(true);
    try {
      const next = await api.regenerateTldr(message.account_id, message.id);
      onTldrRefreshed?.(next);
    } catch (e) {
      console.error("regenerate_tldr failed", e);
      alert(`Regenerate failed: ${e}`);
    } finally {
      setRefreshing(false);
    }
  }

  const hasTldr = !!message.tldr;
  const showTldr = view === "tldr" && hasTldr;
  // Prefer the stored full plain-text body; fall back to the snippet
  // for legacy messages (ingested before the body_plain column
  // migration) or HTML-only mail with no plain-text alternative.
  const fullBody = message.body_plain && message.body_plain.trim().length > 0
    ? message.body_plain
    : message.snippet;
  const body = showTldr ? message.tldr! : fullBody;
  const label = showTldr ? "TL;DR" : "Message";

  return (
    <article
      className="email-detail-card"
      style={{ height: `${height}px`, maxHeight: "none" }}
    >
      <div
        className={`email-detail-grip ${dragging ? "dragging" : ""}`}
        onMouseDown={onGripMouseDown}
        title="Drag to resize"
        aria-label="Resize message panel"
        role="separator"
        aria-orientation="horizontal"
      />
      <header className="email-detail-header">
        <h2>{message.subject}</h2>
        <button
          className="detail-close"
          onClick={onClose}
          aria-label="Close"
          title="Close"
        >
          <span aria-hidden="true">×</span>
        </button>
      </header>
      <div className="email-detail-meta">
        From {message.from} · {new Date(message.received_at).toLocaleString()}
      </div>
      <div className="email-detail-body">
        <div className="detail-text">
          <div className="section-label">{label}</div>
          <p>{body}</p>
        </div>
        <div className="detail-buttons">
          {hasTldr && (
            <button
              className="swap-btn"
              onClick={() => setView((v) => (v === "tldr" ? "full" : "tldr"))}
              title={showTldr ? "Show full message" : "Show TL;DR"}
            >
              <span aria-hidden="true">⇄</span>{" "}
              {showTldr ? "Full" : "TL;DR"}
            </button>
          )}
          <button
            className="swap-btn refresh-tldr-btn"
            onClick={onRefreshTldr}
            disabled={refreshing}
            title="Re-fetch this message and regenerate the TL;DR"
          >
            <span aria-hidden="true" className={refreshing ? "spinning" : ""}>
              ↻
            </span>{" "}
            {refreshing ? "…" : "Refresh"}
          </button>
        </div>
      </div>
    </article>
  );
}

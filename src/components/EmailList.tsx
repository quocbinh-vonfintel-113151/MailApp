import { useEffect, useMemo, useRef, useState } from "react";
import { api, Account, AccountScope, MessageSummary } from "../api";
import { EmailDetail } from "./EmailDetail";
import { accountColor, accountInitial } from "../accountColor";
import type { Indicator } from "./Settings";

type Props = {
  scope: AccountScope;
  label: string;
  version: number;
  indicator: Indicator;
  accounts: Account[];
  onSeenChange: () => void;
};

export const MSG_DRAG_TYPE = "application/x-mailapp-msg";

// Compact key that works as a Set member (msg ids don't contain ":")
const keyOf = (m: { account_id: number; id: string }) => `${m.account_id}:${m.id}`;
const parseKey = (k: string): { account_id: number; id: string } => {
  const i = k.indexOf(":");
  return { account_id: Number(k.slice(0, i)), id: k.slice(i + 1) };
};

export function EmailList({
  scope,
  label,
  version,
  indicator,
  accounts,
  onSeenChange,
}: Props) {
  const [messages, setMessages] = useState<MessageSummary[]>([]);
  const [selected, setSelected] = useState<MessageSummary | null>(null);
  const [detailExpanded, setDetailExpanded] = useState(false);
  const [selection, setSelection] = useState<Set<string>>(new Set());
  const [lastClicked, setLastClicked] = useState<string | null>(null);
  const [lassoRect, setLassoRect] = useState<
    { x: number; y: number; w: number; h: number } | null
  >(null);

  const listRef = useRef<HTMLDivElement>(null);
  const lassoStartRef = useRef<{ x: number; y: number; additive: boolean } | null>(null);
  // Hover-to-seen: mark only after the cursor sits on the row for a moment,
  // so a quick mouse pass doesn't sweep everything into "seen."
  const hoverTimerRef = useRef<number | null>(null);

  const emailByAccount = useMemo(() => {
    const m = new Map<number, string>();
    for (const a of accounts) m.set(a.id, a.email);
    return m;
  }, [accounts]);

  useEffect(() => {
    setSelected(null);
    setDetailExpanded(false);
    setSelection(new Set());
    api.listMessages(scope, label).then(setMessages).catch(console.error);
  }, [scope, label, version]);

  async function openMessage(m: MessageSummary) {
    setSelected(m);
    if (!m.seen) await setSeen(m, true);
  }

  async function setSeen(m: MessageSummary, seen: boolean) {
    try {
      await (seen
        ? api.markMessageSeen(m.account_id, m.id)
        : api.markMessageUnseen(m.account_id, m.id));
      setMessages((prev) =>
        prev.map((x) =>
          x.account_id === m.account_id && x.id === m.id ? { ...x, seen } : x,
        ),
      );
      onSeenChange();
    } catch (e) {
      console.error(e);
    }
  }

  function toggleSeen(e: React.MouseEvent, m: MessageSummary) {
    e.stopPropagation();
    setSeen(m, !m.seen);
  }

  function scheduleHoverSeen(m: MessageSummary) {
    if (m.seen) return;
    setSeen(m, true);
  }

  function cancelHoverSeen() {
    // No-op: hover-seen is instant now. Kept so the onMouseLeave handler
    // still has something to bind to if we reintroduce a debounce later.
    if (hoverTimerRef.current != null) {
      window.clearTimeout(hoverTimerRef.current);
      hoverTimerRef.current = null;
    }
  }

  function handleRowClick(e: React.MouseEvent, m: MessageSummary) {
    const key = keyOf(m);
    if (e.ctrlKey || e.metaKey) {
      e.stopPropagation();
      setSelection((prev) => {
        const next = new Set(prev);
        if (next.has(key)) next.delete(key);
        else next.add(key);
        return next;
      });
      setLastClicked(key);
      return;
    }
    if (e.shiftKey && lastClicked) {
      e.stopPropagation();
      const i1 = messages.findIndex((x) => keyOf(x) === lastClicked);
      const i2 = messages.findIndex((x) => keyOf(x) === key);
      if (i1 !== -1 && i2 !== -1) {
        const [a, b] = [Math.min(i1, i2), Math.max(i1, i2)];
        const ks = messages.slice(a, b + 1).map(keyOf);
        setSelection((prev) => new Set([...prev, ...ks]));
      }
      return;
    }
    // Plain click: clear any selection, open the message.
    if (selection.size > 0) {
      setSelection(new Set());
    }
    openMessage(m);
    setLastClicked(key);
  }

  // Lasso: drag from empty space inside the list. Mousedown on a row hits
  // the row element and never reaches this handler, so HTML5 drag for
  // reclassify is unaffected.
  function onListMouseDown(e: React.MouseEvent<HTMLDivElement>) {
    if (e.target !== e.currentTarget) return;
    if (e.button !== 0) return;
    const additive = e.ctrlKey || e.metaKey;
    lassoStartRef.current = { x: e.clientX, y: e.clientY, additive };
    setLassoRect({ x: e.clientX, y: e.clientY, w: 0, h: 0 });

    const onMove = (ev: MouseEvent) => {
      const s = lassoStartRef.current;
      if (!s) return;
      setLassoRect({
        x: Math.min(s.x, ev.clientX),
        y: Math.min(s.y, ev.clientY),
        w: Math.abs(ev.clientX - s.x),
        h: Math.abs(ev.clientY - s.y),
      });
    };
    const onUp = (ev: MouseEvent) => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      const s = lassoStartRef.current;
      lassoStartRef.current = null;
      setLassoRect(null);
      if (!s) return;

      const minX = Math.min(s.x, ev.clientX);
      const maxX = Math.max(s.x, ev.clientX);
      const minY = Math.min(s.y, ev.clientY);
      const maxY = Math.max(s.y, ev.clientY);
      // A click (0-size drag) shouldn't wipe selection; treat as deselect.
      if (maxX - minX < 3 && maxY - minY < 3) {
        if (!s.additive) setSelection(new Set());
        return;
      }
      const hits = new Set<string>();
      listRef.current?.querySelectorAll<HTMLElement>(
        ".email-row[data-msg-key]",
      ).forEach((el) => {
        const r = el.getBoundingClientRect();
        if (r.right > minX && r.left < maxX && r.bottom > minY && r.top < maxY) {
          const k = el.dataset.msgKey;
          if (k) hits.add(k);
        }
      });
      setSelection((prev) => {
        if (s.additive) {
          const out = new Set(prev);
          hits.forEach((k) => out.add(k));
          return out;
        }
        return hits;
      });
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  async function handleDelete() {
    if (selection.size === 0) return;
    const keys = Array.from(selection);
    // Optimistically drop the rows from the current view (they're moving to
    // "other"), then reclassify them in the backend.
    setMessages((prev) => prev.filter((m) => !selection.has(keyOf(m))));
    setSelection(new Set());
    for (const k of keys) {
      const { account_id, id } = parseKey(k);
      try {
        await api.reclassifyMessage(account_id, id, "other");
      } catch (e) {
        console.error(e);
      }
    }
    onSeenChange();
  }

  // Keyboard Delete / Backspace triggers bulk delete when selection is live.
  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (selection.size === 0) return;
      if (e.key === "Delete" || e.key === "Backspace") {
        // Ignore if the user is typing into an input / contenteditable.
        const tag = (document.activeElement?.tagName || "").toLowerCase();
        if (tag === "input" || tag === "textarea") return;
        e.preventDefault();
        handleDelete();
      }
      if (e.key === "Escape") {
        setSelection(new Set());
      }
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selection]);

  if (messages.length === 0) {
    return (
      <p style={{ color: "var(--fg-muted)" }}>
        No messages in this tab yet. Once Gmail sync runs, they&apos;ll appear here.
      </p>
    );
  }

  return (
    <div
      className={[
        "email-pane",
        selected ? "detail-open" : "",
        selected && detailExpanded ? "detail-expanded" : "",
      ].join(" ")}
    >
      {selection.size > 0 && (
        <button
          className="delete-btn"
          onClick={handleDelete}
          title="Move selected to Everything else (purged daily)"
        >
          <span aria-hidden="true">🗑</span>{" "}
          Delete {selection.size}
        </button>
      )}
      <div
        className="email-list"
        ref={listRef}
        onMouseDown={onListMouseDown}
      >
        {messages.map((m) => {
          const color = accountColor(m.account_id, accounts);
          const k = keyOf(m);
          return (
            <div
              key={k}
              data-msg-key={k}
              className={[
                "email-row",
                m.seen ? "seen" : "unseen",
                selection.has(k) ? "selected" : "",
                selected && keyOf(selected) === k ? "active" : "",
              ].join(" ")}
              style={{ ["--account-color" as string]: color }}
              draggable
              onDragStart={(e) => {
                e.dataTransfer.setData(
                  MSG_DRAG_TYPE,
                  JSON.stringify({ account_id: m.account_id, id: m.id }),
                );
                e.dataTransfer.effectAllowed = "move";
              }}
              onClick={(e) => handleRowClick(e, m)}
              onMouseEnter={() => scheduleHoverSeen(m)}
              onMouseLeave={cancelHoverSeen}
            >
              <button
                type="button"
                className="seen-toggle"
                aria-label={m.seen ? "Mark as unseen" : "Mark as seen"}
                title={m.seen ? "Mark as unseen" : "Mark as seen"}
                onClick={(e) => toggleSeen(e, m)}
              />
              {indicator === "avatar" && (
                <div className="account-avatar" aria-hidden="true">
                  {accountInitial(emailByAccount.get(m.account_id) ?? m.from)}
                </div>
              )}
              <div className="email-header">
                <span className="from">
                  {indicator === "dot" && (
                    <span className="account-dot" aria-hidden="true" />
                  )}
                  {m.from}
                </span>
                <span className="subject">{m.subject}</span>
              </div>
              <div className={`tldr ${m.tldr ? "ai" : "snippet"}`}>
                {m.tldr ?? m.snippet}
              </div>
            </div>
          );
        })}
      </div>
      {lassoRect && (
        <div
          className="lasso-rect"
          style={{
            left: lassoRect.x,
            top: lassoRect.y,
            width: lassoRect.w,
            height: lassoRect.h,
          }}
        />
      )}
      {selected && (
        <EmailDetail
          message={selected}
          onClose={() => {
            setSelected(null);
            setDetailExpanded(false);
          }}
          expanded={detailExpanded}
          onToggleExpand={() => setDetailExpanded((v) => !v)}
        />
      )}
    </div>
  );
}

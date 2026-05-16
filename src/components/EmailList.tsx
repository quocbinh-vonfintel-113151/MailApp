import { useEffect, useMemo, useRef, useState } from "react";
import { api, Account, AccountScope, MessageSummary } from "../api";
import { EmailDetail } from "./EmailDetail";
import { accountColor, accountInitial } from "../accountColor";
import type { Indicator } from "./Settings";
import { TAB_TITLES } from "./Sidebar";

type Props = {
  scope: AccountScope;
  label: string;
  version: number;
  indicator: Indicator;
  accounts: Account[];
  onSeenChange: () => void;
};

export const MSG_DRAG_TYPE = "application/x-mailapp-msg";
// Multi-row drag payload: an array of {account_id, id}. If the dragged
// row isn't part of the current selection, this carries just that one
// row; otherwise it carries every selected row.
export const MSG_DRAG_TYPE_MANY = "application/x-mailapp-msg-many";

// Compact key that works as a Set member (msg ids don't contain ":")
const keyOf = (m: { account_id: number; id: string }) => `${m.account_id}:${m.id}`;

const WEEKDAYS_SHORT = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS_SHORT = [
  "Jan", "Feb", "Mar", "Apr", "May", "Jun",
  "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/** Format the received-at timestamp for the top-right of a row.
 *  - same calendar day  → "Xm" if under an hour, else "Xh"
 *  - within last 7 days → just the weekday ("Mon")
 *  - older              → "Mon Apr 17" (weekday + month + day)
 *  Anything without a parseable date falls back to an empty string. */
function formatRowTime(iso: string): string {
  const d = new Date(iso);
  if (isNaN(d.getTime())) return "";
  const now = new Date();
  const diffMs = now.getTime() - d.getTime();
  const diffMin = Math.floor(diffMs / 60_000);
  const diffH = Math.floor(diffMs / 3_600_000);
  const sameDay =
    d.getFullYear() === now.getFullYear() &&
    d.getMonth() === now.getMonth() &&
    d.getDate() === now.getDate();
  if (sameDay) {
    if (diffMin < 1) return "now";
    if (diffMin < 60) return `${diffMin}m`;
    return `${Math.max(1, diffH)}h`;
  }
  const weekday = WEEKDAYS_SHORT[d.getDay()];
  const diffDays = Math.floor(diffMs / 86_400_000);
  if (diffDays >= 0 && diffDays < 7) {
    return weekday;
  }
  return `${weekday} ${MONTHS_SHORT[d.getMonth()]} ${d.getDate()}`;
}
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
    // If a lasso drag just finished on this row, the browser still
    // fires a click. Eat it so the detail card doesn't pop open for
    // whichever row the cursor happened to be over at mouseup.
    if (justFinishedDragRef.current) {
      justFinishedDragRef.current = false;
      return;
    }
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

  // Suppress the onClick that follows a real lasso-drag mouseup so the
  // user doesn't open the row whose body they just dragged out of.
  // Browsers usually fire click after every mousedown→mouseup pair even
  // when the cursor moved a long way; we explicitly gate handleRowClick
  // on this ref. Cleared synchronously inside handleRowClick.
  const justFinishedDragRef = useRef(false);

  // Core lasso routine. Hoisted out of onListMouseDown so a row's body
  // mousedown can also initiate a lasso (drag handle vs body split).
  // `target` describes which interactive child, if any, the mousedown
  // hit; we use it to bail early when the user grabbed a real button
  // (seen-toggle, mark pills, the avatar drag handle).
  function startLasso(startX: number, startY: number, additive: boolean) {
    const startScrollTop = listRef.current?.scrollTop ?? 0;
    lassoStartRef.current = { x: startX, y: startY, additive };
    setLassoRect({ x: startX, y: startY, w: 0, h: 0 });

    // Snapshot of selection at drag start. For additive drags we fold
    // new hits into this base set; for fresh drags we replace.
    const initial = new Set(selection);

    // Track the last mouse position so the rAF autoscroll loop can
    // re-evaluate even when the pointer hasn't moved but the list has
    // scrolled under it.
    let lastClientX = startX;
    let lastClientY = startY;
    let autoScrollRaf = 0;

    function computeHits(x1: number, y1: number, x2: number, y2: number): Set<string> {
      const hits = new Set<string>();
      listRef.current?.querySelectorAll<HTMLElement>(
        ".email-row[data-msg-key]",
      ).forEach((el) => {
        const r = el.getBoundingClientRect();
        if (r.right > x1 && r.left < x2 && r.bottom > y1 && r.top < y2) {
          const k = el.dataset.msgKey;
          if (k) hits.add(k);
        }
      });
      return hits;
    }

    function applyLasso() {
      const s = lassoStartRef.current;
      if (!s) return;
      // Compensate for any scroll the list has done since drag start:
      // shift the anchor up by the scroll delta so the lasso stays
      // pinned to the SAME row in document space.
      const currentScrollTop = listRef.current?.scrollTop ?? 0;
      const scrollDelta = currentScrollTop - startScrollTop;
      const anchorY = s.y - scrollDelta;
      const minX = Math.min(s.x, lastClientX);
      const maxX = Math.max(s.x, lastClientX);
      const minY = Math.min(anchorY, lastClientY);
      const maxY = Math.max(anchorY, lastClientY);
      setLassoRect({ x: minX, y: minY, w: maxX - minX, h: maxY - minY });

      const hits = computeHits(minX, minY, maxX, maxY);
      if (s.additive) {
        const merged = new Set(initial);
        hits.forEach((k) => merged.add(k));
        setSelection(merged);
      } else {
        setSelection(hits);
      }
    }

    // Autoscroll: when the cursor is near the top or bottom of the list
    // during a lasso drag, nudge the list's scrollTop every frame. The
    // further the cursor is into the edge zone, the faster it scrolls.
    const EDGE = 40; // px zone at top/bottom of the list that triggers scrolling
    const MAX_SPEED = 18; // px per frame at the very edge
    function tickAutoScroll() {
      autoScrollRaf = 0;
      if (!lassoStartRef.current) return;
      const list = listRef.current;
      if (!list) return;
      const r = list.getBoundingClientRect();
      let dy = 0;
      if (lastClientY < r.top + EDGE) {
        const t = Math.max(0, Math.min(1, (r.top + EDGE - lastClientY) / EDGE));
        dy = -MAX_SPEED * t;
      } else if (lastClientY > r.bottom - EDGE) {
        const t = Math.max(0, Math.min(1, (lastClientY - (r.bottom - EDGE)) / EDGE));
        dy = MAX_SPEED * t;
      }
      if (dy !== 0) {
        const before = list.scrollTop;
        list.scrollTop = before + dy;
        if (list.scrollTop !== before) {
          // Scrolled -- recompute lasso against the new row positions.
          applyLasso();
        }
      }
      // Keep ticking as long as the drag is active, even when the mouse
      // isn't moving, so a stationary cursor near the edge still scrolls.
      autoScrollRaf = window.requestAnimationFrame(tickAutoScroll);
    }

    const onMove = (ev: MouseEvent) => {
      if (!lassoStartRef.current) return;
      lastClientX = ev.clientX;
      lastClientY = ev.clientY;
      applyLasso();
      if (!autoScrollRaf) {
        autoScrollRaf = window.requestAnimationFrame(tickAutoScroll);
      }
    };
    const onUp = (ev: MouseEvent) => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      if (autoScrollRaf) {
        window.cancelAnimationFrame(autoScrollRaf);
        autoScrollRaf = 0;
      }
      const s = lassoStartRef.current;
      lassoStartRef.current = null;
      setLassoRect(null);
      if (!s) return;

      const minX = Math.min(s.x, ev.clientX);
      const maxX = Math.max(s.x, ev.clientX);
      const minY = Math.min(s.y, ev.clientY);
      const maxY = Math.max(s.y, ev.clientY);
      // A click (0-size drag) shouldn't wipe selection; treat as deselect
      // unless the user was holding a modifier.
      if (maxX - minX < 3 && maxY - minY < 3) {
        if (!s.additive) setSelection(new Set());
        return;
      }
      // Real drag happened. Suppress the onClick that the browser will
      // fire for the row whose body the user grabbed; otherwise the
      // detail card opens for an unrelated row at the cursor's release
      // point.
      justFinishedDragRef.current = true;
      // onMove already updated selection in real time; nothing to do on up.
    };
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    // Kick off the autoscroll loop immediately so a user who presses
    // and drags down without moving their cursor out of the initial
    // position still triggers edge scrolling if they're already near
    // an edge.
    autoScrollRaf = window.requestAnimationFrame(tickAutoScroll);
  }

  // Mousedown on the empty list background. Forwards to startLasso.
  function onListMouseDown(e: React.MouseEvent<HTMLDivElement>) {
    if (e.target !== e.currentTarget) return;
    if (e.button !== 0) return;
    startLasso(e.clientX, e.clientY, e.ctrlKey || e.metaKey);
  }

  // Mousedown on the body of a row (not the avatar/grip drag handle,
  // not the seen-toggle, not the mark pills). Starts a lasso just like
  // mousedown on the empty background does. The drag handle has its
  // own [data-no-lasso] attribute that we walk up the tree for.
  function onRowMouseDown(e: React.MouseEvent<HTMLDivElement>) {
    if (e.button !== 0) return;
    // Walk up from the actual click target until we hit the row. Any
    // [data-no-lasso] ancestor along the way means "this is a real
    // interactive child -- don't start a lasso."
    let node: HTMLElement | null = e.target as HTMLElement;
    const row = e.currentTarget;
    while (node && node !== row) {
      if (node.dataset && node.dataset.noLasso !== undefined) return;
      node = node.parentElement;
    }
    startLasso(e.clientX, e.clientY, e.ctrlKey || e.metaKey);
  }

  async function reclassifyRow(m: MessageSummary, next: string) {
    try {
      await api.reclassifyMessage(m.account_id, m.id, next);
      // Optimistically drop it from the current view (it's moving).
      setMessages((prev) =>
        prev.filter((x) => !(x.account_id === m.account_id && x.id === m.id)),
      );
      if (selected && selected.account_id === m.account_id && selected.id === m.id) {
        setSelected(null);
      }
      onSeenChange();
    } catch (e) {
      console.error(e);
    }
  }

  async function handleMassSeen() {
    if (selection.size === 0) return;
    const keys = Array.from(selection);
    // Primary action shape depends on the current tab:
    //  - Should respond -> reclassify to "responded"  (Handled)
    //  - Handled        -> reclassify to "respond"    (Revert)
    //  - everything else -> just flip the seen flag    (Seen)
    const moveTo =
      label === "respond" ? "responded"
        : label === "responded" ? "respond"
        : null;
    if (moveTo) {
      setMessages((prev) => prev.filter((m) => !selection.has(keyOf(m))));
      if (selected && selection.has(keyOf(selected))) {
        setSelected(null);
      }
    } else {
      setMessages((prev) =>
        prev.map((m) => (selection.has(keyOf(m)) ? { ...m, seen: true } : m)),
      );
    }
    setSelection(new Set());
    for (const k of keys) {
      const { account_id, id } = parseKey(k);
      try {
        if (moveTo) {
          await api.reclassifyMessage(account_id, id, moveTo);
        } else {
          await api.markMessageSeen(account_id, id);
        }
      } catch (e) {
        console.error(e);
      }
    }
    onSeenChange();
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

  // Page title shown above the list. Display name comes from TAB_TITLES
  // (the same source as the sidebar button labels so the two can't drift),
  // and the counter on the right reports the number of messages in view.
  // Count is pluralised only to the usual English 1/n; zero goes to
  // "no letters" to read cleanly under the empty state.
  const titleText = (TAB_TITLES as Record<string, string>)[label] ?? label;
  const countText =
    messages.length === 0
      ? "no letters"
      : `${messages.length} letter${messages.length === 1 ? "" : "s"}`;
  const header = (
    <header className="email-pane-head">
      <h1 className="email-pane-title">{titleText}</h1>
      <div className="email-pane-count">{countText}</div>
    </header>
  );

  if (messages.length === 0) {
    return (
      <div className="email-pane">
        {header}
        <p style={{ color: "var(--fg-muted)" }}>
          No messages in this tab yet. Once Gmail sync runs, they&apos;ll appear here.
        </p>
      </div>
    );
  }

  return (
    <div className="email-pane">
      {header}
      {selection.size > 0 && (
        <div className="bulk-actions" role="toolbar" aria-label="Bulk actions">
          <span className="bulk-count">{selection.size} selected</span>
          <span className="bulk-sep" aria-hidden="true" />
          <button
            className={`seen-btn ${label === "responded" ? "revert" : ""}`}
            onClick={handleMassSeen}
            title={
              label === "respond"
                ? "Move selected to Handled"
                : label === "responded"
                  ? "Move selected back to Should respond"
                  : "Mark selected as seen"
            }
          >
            <span aria-hidden="true">
              {label === "responded" ? "⤺" : "✓"}
            </span>{" "}
            {label === "respond"
              ? "Handled"
              : label === "responded"
                ? "Revert"
                : "Seen"}
          </button>
          {/* Delete is hidden on Should respond: the flow there is
              "handle it" then let it live in Handled, not bulk-purge. */}
          {label !== "respond" && (
            <button
              className="delete-btn"
              onClick={handleDelete}
              title="Move selected to Everything else and keep them there"
            >
              <span aria-hidden="true">🗑</span> Delete
            </button>
          )}
        </div>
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
              onClick={(e) => handleRowClick(e, m)}
              onMouseDown={onRowMouseDown}
              onMouseEnter={() => scheduleHoverSeen(m)}
              onMouseLeave={cancelHoverSeen}
            >
              <button
                type="button"
                className="seen-toggle"
                data-no-lasso
                aria-label={m.seen ? "Mark as unseen" : "Mark as seen"}
                title={m.seen ? "Mark as unseen" : "Mark as seen"}
                onClick={(e) => toggleSeen(e, m)}
              />
              {/* Drag handle. When the avatar is on, the avatar IS the
                  handle (already a strong visual anchor on the leading
                  edge). When the indicator is "stripe" or "dot", an
                  invisible 24px drag-strip on the leading edge serves
                  the same purpose so reclassify-via-drag still works. */}
              {indicator === "avatar" ? (
                <div
                  className="account-avatar"
                  aria-hidden="true"
                  data-no-lasso
                  draggable
                  title="Drag to reclassify"
                  onDragStart={(e) => {
                    const k = keyOf(m);
                    const many =
                      selection.has(k) && selection.size > 1
                        ? Array.from(selection).map((key) => {
                            const { account_id, id } = parseKey(key);
                            return { account_id, id };
                          })
                        : [{ account_id: m.account_id, id: m.id }];
                    e.dataTransfer.setData(MSG_DRAG_TYPE, JSON.stringify(many[0]));
                    e.dataTransfer.setData(
                      MSG_DRAG_TYPE_MANY,
                      JSON.stringify(many),
                    );
                    e.dataTransfer.effectAllowed = "move";
                  }}
                >
                  {/* Line + center-mark composition: a thin rule runs
                      above the medallion and another below. Each rule
                      is broken by a small ◆ marker (the .account-avatar-
                      mark spans). The .account-avatar-initial sits in
                      the middle as the hairline-outlined diamond. */}
                  <span className="account-avatar-mark account-avatar-mark-top" />
                  <span className="account-avatar-initial">
                    {accountInitial(emailByAccount.get(m.account_id) ?? m.from)}
                  </span>
                  <span className="account-avatar-mark account-avatar-mark-bottom" />
                </div>
              ) : (
                <div
                  className="email-row-grip"
                  aria-hidden="true"
                  data-no-lasso
                  draggable
                  title="Drag to reclassify"
                  onDragStart={(e) => {
                    const k = keyOf(m);
                    const many =
                      selection.has(k) && selection.size > 1
                        ? Array.from(selection).map((key) => {
                            const { account_id, id } = parseKey(key);
                            return { account_id, id };
                          })
                        : [{ account_id: m.account_id, id: m.id }];
                    e.dataTransfer.setData(MSG_DRAG_TYPE, JSON.stringify(many[0]));
                    e.dataTransfer.setData(
                      MSG_DRAG_TYPE_MANY,
                      JSON.stringify(many),
                    );
                    e.dataTransfer.effectAllowed = "move";
                  }}
                />
              )}
              <div className="email-header">
                <div className="email-header-top">
                  <span className="from">
                    {indicator === "dot" && (
                      <span className="account-dot" aria-hidden="true" />
                    )}
                    {m.from}
                  </span>
                  <span className="email-header-trail">
                    {label === "respond" && (
                      <button
                        type="button"
                        className="mark-responded"
                        data-no-lasso
                        onClick={(e) => {
                          e.stopPropagation();
                          reclassifyRow(m, "responded");
                        }}
                        title="Mark handled -- moves to the Handled tab"
                        aria-label="Mark handled"
                      >
                        ✓ Handled
                      </button>
                    )}
                    {label === "responded" && (
                      <button
                        type="button"
                        className="mark-revert"
                        data-no-lasso
                        onClick={(e) => {
                          e.stopPropagation();
                          reclassifyRow(m, "respond");
                        }}
                        title="Move back to Should respond"
                        aria-label="Revert to Should respond"
                      >
                        ⤺ Revert
                      </button>
                    )}
                    <span
                      className="row-time"
                      title={new Date(m.received_at).toLocaleString()}
                    >
                      {formatRowTime(m.received_at)}
                    </span>
                  </span>
                </div>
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
          onClose={() => setSelected(null)}
          onTldrRefreshed={(newTldr) => {
            // Optimistic in-place update so the user sees the new TL;DR
            // immediately without waiting for a full list refetch.
            setMessages((prev) =>
              prev.map((m) =>
                m.account_id === selected.account_id && m.id === selected.id
                  ? { ...m, tldr: newTldr }
                  : m
              )
            );
            setSelected((s) => (s ? { ...s, tldr: newTldr } : s));
          }}
        />
      )}
    </div>
  );
}

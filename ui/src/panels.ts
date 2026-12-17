// The side panels: telemetry on the left, activity on the right. In "collapsible" mode
// each stays open or folded until the user changes it (remembered across launches); in
// "hover" mode both stay out of sight until the pointer reaches the window's edge, then
// slide in over the stage. Whatever the mode, Darling folds both away to show a picture or
// a video (`makeRoom`), and puts them back after.
//
// Each side has two springs: `room`, its share of the grid (the stage grows as it folds),
// and `shown`, how far it has slid in. They move together, except when a panel peeks in
// hover mode: then it slides in without taking room, over the stage.

import { Spring } from "./spring";
import { place, prefersReducedMotion, springTo } from "./springs";

export type PanelMode = "collapsible" | "hover";
type Side = "left" | "right";

const STORE = "darling.panels";
const SPRING = { response: 0.42, damping: 1 };
/** Grace before a peeking panel slides away after the pointer leaves it. */
const LEAVE_MS = 320;

interface Panel {
  side: Side;
  el: HTMLElement;
  fold: HTMLButtonElement;
  tab: HTMLButtonElement;
  zone: HTMLElement;
  name: string;
  /** The user's choice in collapsible mode. */
  open: boolean;
  /** Slid in over the stage in hover mode. */
  peek: boolean;
  room: Spring;
  shown: Spring;
  leaveTimer: number;
}

const app = document.querySelector<HTMLElement>(".app")!;
let mode: PanelMode = "collapsible";
/** Media is on the stage: both panels make room for it. */
let roomForMedia = false;
let raf = 0;
let last = 0;

function load(): Record<Side, boolean> {
  try {
    const v = JSON.parse(localStorage.getItem(STORE) ?? "{}");
    return { left: v.left !== false, right: v.right !== false };
  } catch {
    return { left: true, right: true };
  }
}

function save() {
  localStorage.setItem(
    STORE,
    JSON.stringify({ left: panels.left.open, right: panels.right.open }),
  );
}

function make(side: Side, name: string): Panel {
  const el = document.querySelector<HTMLElement>(`.panel.${side}`)!;
  const open = load()[side];
  const p: Panel = {
    side,
    el,
    name,
    fold: el.querySelector<HTMLButtonElement>(".panel-fold")!,
    tab: document.querySelector<HTMLButtonElement>(`#edge-${side}`)!,
    zone: document.querySelector<HTMLElement>(`#zone-${side}`)!,
    open,
    peek: false,
    room: new Spring(open ? 1 : 0, SPRING),
    shown: new Spring(open ? 1 : 0, SPRING),
    leaveTimer: 0,
  };
  // The load-in animation would hold transform and opacity; the springs take over after.
  // Only the panel's own animation counts (feed rows inside it animate too).
  const settle = (e: AnimationEvent) => {
    if (e.target !== el) return;
    el.classList.add("settled");
    el.removeEventListener("animationend", settle);
  };
  el.addEventListener("animationend", settle);
  return p;
}

const panels: Record<Side, Panel> = {
  left: make("left", "telemetry"),
  right: make("right", "activity"),
};

/** Where each spring should be now. */
function targets(p: Panel): { room: number; shown: number } {
  if (roomForMedia) return { room: 0, shown: p.peek ? 1 : 0 };
  if (mode === "hover") return { room: 0, shown: p.peek ? 1 : 0 };
  return { room: p.open ? 1 : 0, shown: p.open ? 1 : 0 };
}

function apply() {
  const l = panels.left;
  const r = panels.right;
  app.style.setProperty("--lw", String(Math.max(0, l.room.value)));
  app.style.setProperty("--rw", String(Math.max(0, r.room.value)));
  for (const p of [l, r]) {
    const s = Math.min(1, Math.max(0, p.shown.value));
    p.el.style.setProperty("--shown", String(s));
  }
}

function frame(now: number) {
  const dt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
  last = now;
  let busy = false;
  for (const p of [panels.left, panels.right]) {
    p.room.step(dt);
    p.shown.step(dt);
    busy ||= !p.room.settled || !p.shown.settled;
  }
  apply();
  if (busy) raf = requestAnimationFrame(frame);
  else {
    for (const p of [panels.left, panels.right]) {
      p.room.snap(p.room.target);
      p.shown.snap(p.shown.target);
    }
    apply();
    raf = 0;
  }
}

/** Re-targets every spring and syncs what a folded panel exposes to keyboards and readers. */
function sync() {
  const reduce = prefersReducedMotion();
  for (const p of [panels.left, panels.right]) {
    const t = targets(p);
    p.room.target = t.room;
    p.shown.target = t.shown;
    if (reduce) {
      p.room.snap(t.room);
      p.shown.snap(t.shown);
    }
    const visible = t.shown > 0;
    p.el.inert = !visible;
    p.el.classList.toggle("peeking", visible && t.room === 0);
    p.fold.setAttribute("aria-expanded", String(visible));
    p.fold.setAttribute("aria-label", `${visible ? "Hide" : "Show"} ${p.name}`);
    p.fold.title = p.fold.getAttribute("aria-label")!;
    // The edge tab brings a folded panel back (in hover mode it appears on focus only).
    const tabWanted = !visible;
    p.tab.classList.toggle("quiet", mode === "hover");
    p.tab.setAttribute("aria-label", `Show ${p.name}`);
    p.tab.title = `Show ${p.name}`;
    if (tabWanted && p.tab.hidden) {
      p.tab.hidden = false;
      place(p.tab, { opacity: 0 });
      springTo(p.tab, { opacity: 1, response: 0.3 });
    } else if (!tabWanted && !p.tab.hidden) {
      springTo(p.tab, {
        opacity: 0,
        response: 0.2,
        onDone: () => (p.tab.hidden = true),
      });
    }
    p.zone.hidden = mode !== "hover";
  }
  app.classList.toggle("panels-hover", mode === "hover");
  if (reduce) {
    apply();
    return;
  }
  if (!raf) {
    last = performance.now();
    raf = requestAnimationFrame(frame);
  }
}

function setPeek(p: Panel, on: boolean) {
  clearTimeout(p.leaveTimer);
  if (p.peek === on) return;
  p.peek = on;
  sync();
}

/** The fold button and edge tab: in collapsible mode they open and close the panel for
 *  good; in hover mode (or while media is up) they slide it in or away. */
function toggle(p: Panel) {
  if (mode === "hover" || roomForMedia) {
    setPeek(p, !p.peek);
    if (p.peek) p.fold.focus();
    return;
  }
  p.open = !p.open;
  p.peek = false;
  save();
  sync();
  (p.open ? p.fold : p.tab).focus();
}

for (const p of [panels.left, panels.right]) {
  p.fold.addEventListener("click", () => toggle(p));
  p.tab.addEventListener("click", () => toggle(p));
  // Hover mode: the edge strip slides the panel in; leaving it slides it away again.
  p.zone.addEventListener("pointerenter", () => setPeek(p, true));
  p.el.addEventListener("pointerenter", () => clearTimeout(p.leaveTimer));
  p.el.addEventListener("pointerleave", () => {
    if (!p.peek) return;
    clearTimeout(p.leaveTimer);
    p.leaveTimer = window.setTimeout(() => {
      // Keep it while focus is inside (someone tabbing through it).
      if (!p.el.contains(document.activeElement)) setPeek(p, false);
    }, LEAVE_MS);
  });
  p.el.addEventListener("focusout", (e) => {
    if (p.peek && !p.el.contains(e.relatedTarget as Node | null))
      setPeek(p, false);
  });
}

/** Collapsible (the default) or hover (progressive disclosure), from Settings. */
export function setPanelMode(m: PanelMode) {
  if (m === mode) return;
  mode = m;
  panels.left.peek = panels.right.peek = false;
  sync();
}

/** Darling is showing a picture or video: fold both panels away (true), or put them back
 *  as the user had them (false). */
export function makeRoom(on: boolean) {
  if (roomForMedia === on) return;
  roomForMedia = on;
  panels.left.peek = panels.right.peek = false;
  sync();
}

/** Esc closes a peeking panel first. Returns true when it did. */
export function dismissPeek(): boolean {
  const p = [panels.left, panels.right].find((x) => x.peek);
  if (!p) return false;
  setPeek(p, false);
  return true;
}

// First paint: no travel, just the remembered state.
for (const p of [panels.left, panels.right]) {
  p.tab.hidden = true;
  p.zone.hidden = true;
}
apply();
sync();

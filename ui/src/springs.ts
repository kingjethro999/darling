import { Spring } from "./spring";

/**
 * Interruptible DOM springs — the animation equivalent of Apple's additive animations.
 *
 * Every call re-targets springs that hold the element's *current presentation value*
 * (parsed from its live computed style) and its current velocity, so an element can be
 * grabbed, reversed, or re-targeted at any instant with no jump and no velocity "brick wall".
 * Exit paths reuse the same springs backwards, keeping enter/exit spatially symmetric.
 */

export const reducedMotionQuery = matchMedia(
  "(prefers-reduced-motion: reduce)",
);
export const prefersReducedMotion = () => reducedMotionQuery.matches;

export interface SpringValues {
  opacity?: number;
  y?: number;
  scale?: number;
}

export interface SpringOptions extends SpringValues {
  response?: number;
  damping?: number;
  /** Keep the element's translateX(-50%) centring while y/scale animate. */
  centered?: boolean;
  /** Initial y velocity in px/s, handed off from a gesture (drag release, flick). */
  velocityY?: number;
  /** Start y in px (e.g. a drag offset) instead of the parsed presentation value. */
  fromY?: number;
  onDone?: () => void;
}

interface AnimState {
  o: Spring;
  y: Spring;
  s: Spring;
  raf: number;
  timer: number;
  id: number;
  last: number;
  centered: boolean;
  onDone?: () => void;
}

const states = new WeakMap<HTMLElement, AnimState>();

function parseOpacity(el: HTMLElement): number {
  const v = parseFloat(getComputedStyle(el).opacity);
  return Number.isFinite(v) ? v : 1;
}

function parseTransform(el: HTMLElement): { y: number; scale: number } {
  const t = getComputedStyle(el).transform;
  if (!t || t === "none") return { y: 0, scale: 1 };
  const m = /matrix\(([^)]+)\)/.exec(t)?.[1]?.split(",").map(Number);
  if (!m || m.length < 6) return { y: 0, scale: 1 };
  return { scale: m[0] || 1, y: m[5] || 0 };
}

function state(el: HTMLElement): AnimState {
  let st = states.get(el);
  if (!st) {
    const { y, scale } = parseTransform(el);
    st = {
      o: new Spring(parseOpacity(el)),
      y: new Spring(y),
      s: new Spring(scale),
      raf: 0,
      timer: 0,
      id: 0,
      last: 0,
      centered: false,
    };
    states.set(el, st);
  }
  return st;
}

/** Adopt the element's live on-screen values (velocity is kept, so reversals blend). */
function syncPresentation(el: HTMLElement, st: AnimState) {
  const { y, scale } = parseTransform(el);
  st.o.value = parseOpacity(el);
  st.y.value = y;
  st.s.value = scale;
}

function apply(el: HTMLElement, st: AnimState) {
  el.style.opacity = String(Math.max(0, Math.min(1, st.o.value)));
  el.style.transform = `${st.centered ? "translateX(-50%) " : ""}translateY(${st.y.value}px) scale(${st.s.value})`;
}

function frame(el: HTMLElement, st: AnimState, id: number) {
  return (now: number) => {
    if (states.get(el) !== st || st.id !== id) return;
    st.raf = 0;
    const dt = Math.min(0.05, Math.max(0.001, (now - st.last) / 1000));
    st.last = now;
    st.o.step(dt);
    st.y.step(dt);
    st.s.step(dt);
    apply(el, st);
    if (st.o.settled && st.y.settled && st.s.settled) {
      st.o.snap(st.o.target);
      st.y.snap(st.y.target);
      st.s.snap(st.s.target);
      apply(el, st);
      const done = st.onDone;
      st.onDone = undefined;
      done?.();
      return;
    }
    st.raf = requestAnimationFrame(frame(el, st, id));
  };
}

/** Set values instantly (the start pose for an entrance spring). */
export function place(el: HTMLElement, vals: SpringValues, centered = false) {
  const st = state(el);
  st.id++;
  cancelAnimationFrame(st.raf);
  st.raf = 0;
  clearTimeout(st.timer);
  st.onDone = undefined;
  st.centered = centered;
  if (vals.opacity !== undefined) st.o.snap(vals.opacity);
  if (vals.y !== undefined) st.y.snap(vals.y);
  if (vals.scale !== undefined) st.s.snap(vals.scale);
  apply(el, st);
}

/** Stop any running spring on the element (its onDone is dropped) — e.g. when a drag grabs it. */
export function cancelSpring(el: HTMLElement) {
  const st = states.get(el);
  if (!st) return;
  st.id++;
  cancelAnimationFrame(st.raf);
  st.raf = 0;
  clearTimeout(st.timer);
  st.onDone = undefined;
}

/** Spring the element toward the given values from wherever it currently is — velocity included. */
export function springTo(el: HTMLElement, opts: SpringOptions) {
  const st = state(el);
  st.id++;
  const id = st.id;
  cancelAnimationFrame(st.raf);
  st.raf = 0;
  clearTimeout(st.timer);
  st.onDone = undefined;
  if (opts.centered !== undefined) st.centered = opts.centered;

  if (prefersReducedMotion()) {
    // Cross-fade only: no translation, no scale, no overshoot.
    el.style.transition = "opacity 160ms ease";
    el.style.opacity = String(opts.opacity ?? parseOpacity(el));
    el.style.transform = st.centered ? "translateX(-50%)" : "";
    if (opts.opacity !== undefined) st.o.snap(opts.opacity);
    if (opts.y !== undefined) st.y.snap(opts.y);
    if (opts.scale !== undefined) st.s.snap(opts.scale);
    const done = opts.onDone;
    st.timer = window.setTimeout(() => {
      el.style.transition = "";
      done?.();
    }, 170);
    return;
  }

  syncPresentation(el, st);
  if (opts.fromY !== undefined) st.y.value = opts.fromY;
  if (opts.velocityY !== undefined) st.y.velocity = opts.velocityY;
  if (opts.response !== undefined || opts.damping !== undefined) {
    const r = opts.response ?? 0.4;
    const d = opts.damping ?? 1;
    st.o.configure(r, d);
    st.y.configure(r, d);
    st.s.configure(r, d);
  }
  if (opts.opacity !== undefined) st.o.target = opts.opacity;
  if (opts.y !== undefined) st.y.target = opts.y;
  if (opts.scale !== undefined) st.s.target = opts.scale;
  st.onDone = opts.onDone;
  st.last = performance.now();
  apply(el, st);
  st.raf = requestAnimationFrame(frame(el, st, id));
}

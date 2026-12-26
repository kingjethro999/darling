import { Spring } from "./spring";
import type { Season } from "./season";

export type ReactorState =
  "idle" | "listening" | "thinking" | "speaking" | "alert" | "offline";

const AMBER: [number, number, number] = [255, 184, 77];
const RED: [number, number, number] = [255, 95, 102];

interface SeasonPalette {
  accent: [number, number, number];
  marker: string | null;
  sweepSecondary: string | null;
}

const SEASON_PALETTES: Record<Season, SeasonPalette> = {
  none: { accent: [116, 226, 255], marker: null, sweepSecondary: null },
  christmas: {
    accent: [246, 200, 110],
    marker: "rgba(232,74,95,0.92)",
    sweepSecondary: "232,74,95",
  },
  newyear: {
    accent: [245, 210, 126],
    marker: "rgba(155,190,255,0.92)",
    sweepSecondary: "155,190,255",
  },
  valentines: {
    accent: [255, 118, 162],
    marker: "rgba(255,205,222,0.92)",
    sweepSecondary: "255,205,222",
  },
  halloween: {
    accent: [255, 146, 56],
    marker: "rgba(170,118,255,0.92)",
    sweepSecondary: "170,118,255",
  },
};

const ACCENT: [number, number, number] = SEASON_PALETTES.none.accent;

interface Params {
  spin: number; // ring rotation speed multiplier
  glow: number; // core intensity 0..1
  bars: number; // radial bar amplitude 0..1
  sweep: number; // thinking sweep visibility 0..1
}

const TARGETS: Record<ReactorState, Params> = {
  idle: { spin: 1, glow: 0.45, bars: 0.06, sweep: 0 },
  listening: { spin: 1.6, glow: 0.8, bars: 1, sweep: 0 },
  thinking: { spin: 4.2, glow: 0.7, bars: 0.15, sweep: 1 },
  speaking: { spin: 1.4, glow: 0.95, bars: 0.75, sweep: 0 },
  alert: { spin: 0.4, glow: 0.7, bars: 0.1, sweep: 0 },
  offline: { spin: 0.15, glow: 0.12, bars: 0, sweep: 0 },
};

/** The arc reactor: concentric instrument rings driven entirely by springs. */
export class Reactor {
  private ctx: CanvasRenderingContext2D;
  private state: ReactorState | null = null;
  private season: Season = "none";
  private accentRgb: [number, number, number] = ACCENT;
  private spin = new Spring(1, { response: 0.9 });
  private glow = new Spring(0, { response: 0.6 });
  private bars = new Spring(0, { response: 0.35 });
  private sweep = new Spring(0, { response: 0.5 });
  private level = new Spring(0, { damping: 0.7, response: 0.12 });
  private color = {
    r: new Spring(ACCENT[0], { response: 0.5 }),
    g: new Spring(ACCENT[1], { response: 0.5 }),
    b: new Spring(ACCENT[2], { response: 0.5 }),
  };
  private angle = 0;
  private last = performance.now();
  private t = 0;
  private readonly reduced = matchMedia("(prefers-reduced-motion: reduce)")
    .matches;
  private size = 0;
  private readonly noise = Array.from(
    { length: 72 },
    (_, i) => 0.55 + 0.45 * Math.sin(i * 2.399),
  );

  constructor(private canvas: HTMLCanvasElement) {
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("2D canvas unavailable");
    this.ctx = ctx;
    new ResizeObserver(() => this.resize()).observe(canvas);
    document.addEventListener("visibilitychange", () => {
      this.last = performance.now();
    });
    this.resize();
    this.setState("idle");
    requestAnimationFrame(this.frame);
  }

  setSeason(season: Season) {
    if (season === this.season) return;
    this.season = season;
    this.accentRgb = SEASON_PALETTES[season].accent;
    if (this.state !== "alert" && this.state !== "offline") {
      this.color.r.target = this.accentRgb[0];
      this.color.g.target = this.accentRgb[1];
      this.color.b.target = this.accentRgb[2];
    }
  }

  setState(s: ReactorState) {
    if (s === this.state) return; // tokens refresh state constantly; re-targeting is a no-op
    this.state = s;
    const p = TARGETS[s];
    this.spin.target = p.spin;
    this.glow.target = p.glow;
    this.bars.target = p.bars;
    this.sweep.target = p.sweep;
    const c = s === "alert" ? AMBER : s === "offline" ? RED : this.accentRgb;
    this.color.r.target = c[0];
    this.color.g.target = c[1];
    this.color.b.target = c[2];
  }

  /** Live microphone / voice level, 0..1. */
  setLevel(v: number) {
    this.level.target = Math.max(0, Math.min(1, v));
  }

  private resize() {
    const rect = this.canvas.getBoundingClientRect();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.size = Math.max(1, Math.min(rect.width, rect.height));
    this.canvas.width = Math.round(this.size * dpr);
    this.canvas.height = Math.round(this.size * dpr);
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  private frame = (now: number) => {
    const dt = Math.min(0.05, (now - this.last) / 1000);
    if (document.hidden) {
      this.last = now;
      requestAnimationFrame(this.frame);
      return;
    }
    this.last = now;
    this.t += dt;
    const spin = this.spin.step(dt);
    const glow = this.glow.step(dt);
    const bars = this.bars.step(dt);
    const sweep = this.sweep.step(dt);
    // While speaking there is no mic level, so synthesise a soft voice envelope.
    if (this.state === "speaking")
      this.level.target = this.reduced
        ? 0.4
        : 0.35 +
          0.3 * Math.abs(Math.sin(this.t * 7.3) * Math.sin(this.t * 3.1));
    else if (this.state !== "listening") this.level.target = 0;
    const level = this.level.step(dt);
    const rgb = `${this.color.r.step(dt) | 0},${this.color.g.step(dt) | 0},${this.color.b.step(dt) | 0}`;
    this.angle += dt * 0.12 * spin * (this.reduced ? 0.15 : 1);
    this.draw(rgb, glow, bars, sweep, level);
    requestAnimationFrame(this.frame);
  };

  private draw(
    rgb: string,
    glow: number,
    bars: number,
    sweep: number,
    level: number,
  ) {
    const { ctx, size } = this;
    const c = size / 2;
    const R = size * 0.46;
    const col = (a: number) => `rgba(${rgb},${a})`;
    ctx.clearRect(0, 0, size, size);
    ctx.save();
    ctx.translate(c, c);
    ctx.lineCap = "round";

    // 1 — outer tick ring
    ctx.save();
    ctx.rotate(this.angle * 0.5);
    for (let i = 0; i < 180; i++) {
      const a = (i / 180) * Math.PI * 2;
      const major = i % 15 === 0;
      const len = major ? R * 0.05 : i % 5 === 0 ? R * 0.028 : R * 0.014;
      ctx.strokeStyle = col(major ? 0.7 : 0.22);
      ctx.lineWidth = major ? 1.4 : 1;
      ctx.beginPath();
      ctx.moveTo(Math.cos(a) * R, Math.sin(a) * R);
      ctx.lineTo(Math.cos(a) * (R - len), Math.sin(a) * (R - len));
      ctx.stroke();
    }
    ctx.restore();

    // 2 — segmented arc ring (counter-rotating)
    ctx.save();
    ctx.rotate(-this.angle * 1.3);
    const r2 = R * 0.86;
    ctx.lineWidth = R * 0.022;
    for (let i = 0; i < 6; i++) {
      const start = (i / 6) * Math.PI * 2 + 0.07;
      const len = (Math.PI * 2) / 6 - 0.14 - (i % 2 ? 0.28 : 0);
      ctx.strokeStyle = col(i % 2 ? 0.28 : 0.62);
      ctx.beginPath();
      ctx.arc(0, 0, r2, start, start + len);
      ctx.stroke();
    }
    ctx.restore();

    // 3 — thin data circle with a travelling marker
    const r3 = R * 0.76;
    ctx.strokeStyle = col(0.18);
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.arc(0, 0, r3, 0, Math.PI * 2);
    ctx.stroke();
    const m = this.angle * 2.2;
    const palette = SEASON_PALETTES[this.season];
    ctx.fillStyle = palette.marker ?? col(0.9);
    ctx.beginPath();
    ctx.arc(Math.cos(m) * r3, Math.sin(m) * r3, 2.2, 0, Math.PI * 2);
    ctx.fill();

    // 4 — thinking sweep
    if (sweep > 0.01) {
      ctx.save();
      ctx.rotate(this.angle * 6);
      ctx.strokeStyle = col(0.85 * sweep);
      ctx.lineWidth = R * 0.03;
      ctx.beginPath();
      ctx.arc(0, 0, R * 0.67, 0, Math.PI * 0.42);
      ctx.stroke();
      ctx.strokeStyle = palette.sweepSecondary
        ? `rgba(${palette.sweepSecondary},${0.55 * sweep})`
        : col(0.35 * sweep);
      ctx.beginPath();
      ctx.arc(0, 0, R * 0.67, Math.PI, Math.PI * 1.18);
      ctx.stroke();
      ctx.restore();
    }

    // 5 — radial voice bars
    const n = this.noise.length;
    const inner = R * 0.42;
    ctx.lineWidth = Math.max(1.5, R * 0.012);
    for (let i = 0; i < n; i++) {
      const a = (i / n) * Math.PI * 2 - Math.PI / 2;
      const wobble = this.reduced
        ? 0.65
        : 0.5 +
          0.5 *
            Math.sin(this.t * 5 + i * 0.7) *
            Math.sin(this.t * 2.3 + i * 1.3);
      const amp = bars * (0.08 + level * 0.92 * (this.noise[i] ?? 1) * wobble);
      const len = R * 0.03 + R * 0.17 * amp;
      ctx.strokeStyle = col(0.25 + 0.6 * amp);
      ctx.beginPath();
      ctx.moveTo(Math.cos(a) * inner, Math.sin(a) * inner);
      ctx.lineTo(Math.cos(a) * (inner + len), Math.sin(a) * (inner + len));
      ctx.stroke();
    }

    // 6 — core: light is the only "effect" — a blurred emission, not a gradient fill
    const breathe = this.reduced ? 0 : Math.sin(this.t * 1.6) * 0.04;
    const coreR = R * (0.25 + level * 0.03 + breathe * 0.2);
    ctx.save();
    ctx.shadowColor = col(0.9);
    ctx.shadowBlur = R * (0.18 + 0.32 * glow);
    ctx.strokeStyle = col(0.55 + 0.45 * glow);
    ctx.lineWidth = R * 0.028;
    ctx.beginPath();
    ctx.arc(0, 0, coreR, 0, Math.PI * 2);
    ctx.stroke();
    ctx.restore();
    // triangular inner frame (reactor geometry)
    ctx.save();
    ctx.rotate(-this.angle * 0.8);
    ctx.strokeStyle = col(0.35 + 0.4 * glow);
    ctx.lineWidth = 1.2;
    ctx.beginPath();
    for (let i = 0; i <= 3; i++) {
      const a = (i / 3) * Math.PI * 2 - Math.PI / 2;
      const x = Math.cos(a) * coreR * 0.72;
      const y = Math.sin(a) * coreR * 0.72;
      if (i === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
    ctx.restore();
    ctx.fillStyle = col(0.25 + 0.6 * glow);
    ctx.shadowColor = col(1);
    ctx.shadowBlur = R * 0.12 * glow;
    ctx.beginPath();
    ctx.arc(0, 0, coreR * 0.2, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  }
}

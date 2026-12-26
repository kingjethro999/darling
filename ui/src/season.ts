// Seasonal HUD theming & subtle ambient effects.
// Extensible: add future seasons (Halloween, Lunar New Year, etc.) here and in config.rs.

export type Season = "none" | "christmas";
export type ThemePref = "auto" | "default" | "christmas";

/** Active seasonal theme on a given date (Christmas: Dec 10 through Jan 5). */
export function activeSeasonOn(d = new Date()): Season {
  const m = d.getMonth() + 1;
  const day = d.getDate();
  return (m === 12 && day >= 10) || (m === 1 && day <= 5)
    ? "christmas"
    : "none";
}

/** Resolves a user preference against a calendar date. */
export function resolveSeason(pref: ThemePref, d = new Date()): Season {
  if (pref === "default") return "none";
  if (pref === "christmas") return "christmas";
  return activeSeasonOn(d);
}

interface Flake {
  x: number; // normalized 0..1
  y: number; // normalized 0..1
  r: number; // px
  speed: number; // normalized height per sec
  sway: number; // normalized width amplitude
  phase: number;
  alpha: number;
}

/** Subtle ambient snow canvas behind HUD panels (pauses when hidden or reduced-motion). */
export class SeasonFx {
  private ctx: CanvasRenderingContext2D | null;
  private season: Season = "none";
  private flakes: Flake[] = [];
  private raf = 0;
  private last = 0;
  private t = 0;
  private width = 0;
  private height = 0;
  private readonly reduced = matchMedia("(prefers-reduced-motion: reduce)")
    .matches;

  constructor(private canvas: HTMLCanvasElement) {
    this.ctx = canvas.getContext("2d");
    this.flakes = Array.from({ length: 36 }, (_, i) => ({
      x: (((i * 0.6180339887) % 1) + 1) % 1,
      y: (((i * 0.3819660113 + i * 0.07) % 1) + 1) % 1,
      r: 0.9 + (i % 5) * 0.32,
      speed: 0.012 + (i % 7) * 0.0045,
      sway: 0.008 + (i % 4) * 0.004,
      phase: i * 1.13,
      alpha: 0.12 + (i % 6) * 0.05,
    }));
    new ResizeObserver(() => this.resize()).observe(canvas);
    document.addEventListener("visibilitychange", () => {
      this.last = performance.now();
    });
    this.resize();
  }

  setSeason(season: Season) {
    if (season === this.season) return;
    this.season = season;
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    if (season === "none") {
      this.canvas.hidden = true;
      this.ctx?.clearRect(0, 0, this.width, this.height);
      return;
    }
    this.canvas.hidden = false;
    this.resize();
    if (this.reduced) {
      this.draw(0);
      return;
    }
    this.last = performance.now();
    this.raf = requestAnimationFrame(this.frame);
  }

  private resize() {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    this.width = Math.max(1, window.innerWidth);
    this.height = Math.max(1, window.innerHeight);
    this.canvas.width = Math.round(this.width * dpr);
    this.canvas.height = Math.round(this.height * dpr);
    this.ctx?.setTransform(dpr, 0, 0, dpr, 0, 0);
    if (this.season !== "none" && this.reduced) this.draw(0);
  }

  private frame = (now: number) => {
    this.raf = 0;
    if (this.season === "none") return;
    const dt = Math.min(0.05, Math.max(0.001, (now - this.last) / 1000));
    this.last = now;
    if (!document.hidden) {
      this.t += dt;
      for (const f of this.flakes) {
        f.y += f.speed * dt;
        if (f.y > 1.04) {
          f.y = -0.04;
        }
      }
      this.draw(this.t);
    }
    this.raf = requestAnimationFrame(this.frame);
  };

  private draw(t: number) {
    const { ctx, width, height } = this;
    if (!ctx) return;
    ctx.clearRect(0, 0, width, height);
    for (const f of this.flakes) {
      const x = (f.x + Math.sin(t * 0.65 + f.phase) * f.sway) * width;
      const y = f.y * height;
      ctx.fillStyle = `rgba(244, 251, 255, ${f.alpha})`;
      ctx.beginPath();
      ctx.arc(x, y, f.r, 0, Math.PI * 2);
      ctx.fill();
    }
  }
}

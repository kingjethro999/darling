// Seasonal HUD theming & subtle ambient effects.
// Mirrors active_season_on / resolve_season in crates/jarvis-core/src/config.rs.

export type Season =
  "none" | "christmas" | "newyear" | "valentines" | "halloween";
export type ThemePref =
  "auto" | "default" | "christmas" | "newyear" | "valentines" | "halloween";

/** Active seasonal theme on a given date.
 *  Christmas: Dec 10–30 · New Year: Dec 31–Jan 5 · Valentine's: Feb 10–16 · Halloween: Oct 24–Nov 1. */
export function activeSeasonOn(d = new Date()): Season {
  const m = d.getMonth() + 1;
  const day = d.getDate();
  if (m === 12 && day >= 10 && day <= 30) return "christmas";
  if ((m === 12 && day === 31) || (m === 1 && day <= 5)) return "newyear";
  if (m === 2 && day >= 10 && day <= 16) return "valentines";
  if ((m === 10 && day >= 24) || (m === 11 && day === 1)) return "halloween";
  return "none";
}

/** Resolves a user preference against a calendar date. */
export function resolveSeason(pref: ThemePref, d = new Date()): Season {
  if (pref === "default") return "none";
  if (pref !== "auto") return pref;
  return activeSeasonOn(d);
}

interface Particle {
  x: number; // normalized 0..1
  y: number; // normalized 0..1
  r: number; // px
  speed: number; // normalized height per sec
  sway: number; // normalized width amplitude
  phase: number;
  alpha: number;
  variant: number;
}

/** Subtle ambient seasonal canvas behind HUD panels (pauses when hidden or reduced-motion). */
export class SeasonFx {
  private ctx: CanvasRenderingContext2D | null;
  private season: Season = "none";
  private particles: Particle[] = [];
  private raf = 0;
  private last = 0;
  private t = 0;
  private width = 0;
  private height = 0;
  private readonly reduced = matchMedia("(prefers-reduced-motion: reduce)")
    .matches;

  constructor(private canvas: HTMLCanvasElement) {
    this.ctx = canvas.getContext("2d");
    this.particles = Array.from({ length: 36 }, (_, i) => ({
      x: (((i * 0.6180339887) % 1) + 1) % 1,
      y: (((i * 0.3819660113 + i * 0.07) % 1) + 1) % 1,
      r: 0.9 + (i % 5) * 0.32,
      speed: 0.012 + (i % 7) * 0.0045,
      sway: 0.008 + (i % 4) * 0.004,
      phase: i * 1.13,
      alpha: 0.12 + (i % 6) * 0.05,
      variant: i % 3,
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
      const rising = this.season === "newyear" || this.season === "halloween";
      for (const p of this.particles) {
        if (rising) {
          p.y -= p.speed * 0.78 * dt;
          if (p.y < -0.04) p.y = 1.04;
        } else {
          p.y += p.speed * dt;
          if (p.y > 1.04) p.y = -0.04;
        }
      }
      this.draw(this.t);
    }
    this.raf = requestAnimationFrame(this.frame);
  };

  private draw(t: number) {
    const { ctx, width, height, season } = this;
    if (!ctx) return;
    ctx.clearRect(0, 0, width, height);
    for (const p of this.particles) {
      const x = (p.x + Math.sin(t * 0.65 + p.phase) * p.sway) * width;
      const y = p.y * height;
      const twinkle = this.reduced
        ? 1
        : 0.65 + 0.35 * Math.sin(t * 1.9 + p.phase * 1.7);

      if (season === "christmas") {
        ctx.fillStyle = `rgba(244, 251, 255, ${p.alpha})`;
        ctx.beginPath();
        ctx.arc(x, y, p.r, 0, Math.PI * 2);
        ctx.fill();
      } else if (season === "newyear") {
        const a = p.alpha * twinkle;
        ctx.fillStyle =
          p.variant === 0
            ? `rgba(245, 210, 126, ${a * 1.15})`
            : p.variant === 1
              ? `rgba(220, 230, 247, ${a})`
              : `rgba(155, 190, 255, ${a})`;
        if (p.variant === 0) {
          // Crisp micro 4-point star glint.
          const s = p.r * 2.4;
          const k = s * 0.28;
          ctx.beginPath();
          ctx.moveTo(x, y - s);
          ctx.lineTo(x + k, y - k);
          ctx.lineTo(x + s, y);
          ctx.lineTo(x + k, y + k);
          ctx.lineTo(x, y + s);
          ctx.lineTo(x - k, y + k);
          ctx.lineTo(x - s, y);
          ctx.lineTo(x - k, y - k);
          ctx.closePath();
          ctx.fill();
        } else {
          ctx.beginPath();
          ctx.arc(x, y, p.r * 0.9, 0, Math.PI * 2);
          ctx.fill();
        }
      } else if (season === "valentines") {
        // Gentle falling rose-petal ellipses.
        ctx.save();
        ctx.translate(x, y);
        ctx.rotate(t * 0.45 + p.phase);
        ctx.fillStyle =
          p.variant === 0
            ? `rgba(255, 118, 162, ${p.alpha * 0.95})`
            : `rgba(255, 194, 212, ${p.alpha * 0.8})`;
        ctx.beginPath();
        ctx.ellipse(0, 0, p.r * 2.1, p.r * 1.1, 0, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      } else if (season === "halloween") {
        // Slow rising pumpkin-amber embers and spectral-violet fireflies.
        const a = p.alpha * twinkle;
        ctx.fillStyle =
          p.variant === 0
            ? `rgba(170, 118, 255, ${a * 0.95})`
            : `rgba(255, 146, 56, ${a * 1.1})`;
        ctx.beginPath();
        ctx.arc(x, y, p.r * 1.05, 0, Math.PI * 2);
        ctx.fill();
      }
    }
  }
}

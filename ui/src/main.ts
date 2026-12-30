import { Reactor, type ReactorState } from "./reactor";
import { resolveSeason, SeasonFx, type Season, type ThemePref } from "./season";
import { Spring } from "./spring";
import { place, prefersReducedMotion, springTo } from "./springs";
import { backend } from "./backend";
import { iconForTool, svgIcon, type IconName } from "./icons";
import { connectedCount, keysOpen, openKeys } from "./keys";
import { closeMedia, mediaOpen } from "./media";
import { dismissPeek, setPanelMode, type PanelMode } from "./panels";
import {
  foundList,
  importKeys,
  listNames,
  seekKeys,
  summary,
  ticked,
  type FoundKey,
  type SeekResult,
} from "./seek";

// ------------------------------------------------------------------ types

interface Volume {
  percent: number;
  muted: boolean;
}
interface Stats {
  cpu: number;
  ram: number;
  ram_used_gb: number;
  ram_total_gb: number;
  disk: number;
  disk_free_gb: number;
  battery: { percent: number; status: string } | null;
  down_kbs: number;
  up_kbs: number;
  volume: Volume | null;
  brightness: number | null;
  load: number;
  uptime_h: number;
  host: string;
  cores: number;
}
type AgentEvent =
  | { kind: "start"; turn: number }
  | { kind: "token"; turn: number; text: string }
  | { kind: "retract"; turn: number }
  | {
      kind: "tool_start";
      turn: number;
      id: string;
      name: string;
      args: Record<string, unknown>;
    }
  | {
      kind: "tool_end";
      turn: number;
      id: string;
      name: string;
      ok: boolean;
      summary: string;
    }
  | { kind: "narrate"; turn: number; text: string }
  | { kind: "phase"; turn: number; phase: string; model: string }
  | { kind: "plan"; turn: number; goal: string; steps: string[] }
  | { kind: "checklist"; turn: number; items: CheckItem[] }
  | { kind: "done"; turn: number; text: string; provider: string }
  | { kind: "error"; turn: number; message: string }
  | { kind: "cancelled" };
interface CheckItem {
  id: string;
  content: string;
  status: "pending" | "in_progress" | "completed" | "cancelled";
}
type VoiceName = "female" | "male" | "friendly";
type WakeSensitivity = "low" | "medium" | "high";
interface Prefs {
  name: string;
  voice: VoiceName;
  wake_word: boolean;
  wake_sensitivity: WakeSensitivity;
  autopilot: boolean;
  learning: boolean;
  proactive: boolean;
  /** Start in the tray at login (absent in older previews). */
  start_at_login?: boolean;
  /** The user's own words on how Darling should be (SOUL.md). */
  persona?: string;
  follow_up: boolean;
  duck_audio?: boolean;
  spoken: boolean;
  onboarded: boolean;
  admin: boolean;
  wake_ready: boolean;
  voice_input: boolean;
  providers: string[];
  /** The internet is reachable. */
  online: boolean;
  /** The local model Darling can think with offline, if any. */
  local_model: string | null;
  /** Chosen microphone id or name; "" for the system default. */
  mic: string;
  /** ISO 639-1 code; "" to detect. */
  language: string;
  /** Names and terms speech-to-text should spell right. */
  vocabulary?: string[];
  /** Uncensored mode is chosen (in effect only when `can_uncensor`). */
  uncensored?: boolean;
  /** At least one uncensored provider is available. */
  can_uncensor?: boolean;
  /** Human-readable uncensored providers in order. */
  uncensored_providers?: string[];
  /** Side panels: collapsible (default) or on hover. */
  panels?: PanelMode;
  /** Seasonal theme preference (auto, default, christmas, newyear, valentines, halloween). */
  theme?: ThemePref;
  /** Resolved active season from backend calendar date + preference. */
  season?: Season;
  /** Check for updates on launch and every 5 hours, install, and restart. */
  auto_update?: boolean;
}

const $ = <T extends HTMLElement = HTMLElement>(sel: string) => {
  const el = document.querySelector<T>(sel);
  if (!el) throw new Error(`missing ${sel}`);
  return el;
};

/** Custom, keyboard-operable menu backed by the existing select/change contract. */
class CustomSelect {
  private readonly wrapper: HTMLDivElement;
  private readonly trigger: HTMLButtonElement;
  private readonly valueText: HTMLSpanElement;
  private readonly list: HTMLDivElement;
  private open = false;

  constructor(private readonly select: HTMLSelectElement) {
    this.wrapper = document.createElement("div");
    this.wrapper.className = "custom-select";
    this.wrapper.dataset.select = select.id;
    this.trigger = document.createElement("button");
    this.trigger.type = "button";
    this.trigger.className = "custom-select-trigger";
    this.trigger.id = `${select.id}-trigger`;
    this.trigger.setAttribute("role", "combobox");
    this.trigger.setAttribute("aria-haspopup", "listbox");
    this.trigger.setAttribute("aria-expanded", "false");
    this.trigger.setAttribute("aria-controls", `${select.id}-list`);
    this.valueText = document.createElement("span");
    this.valueText.className = "custom-select-value";
    const chevron = document.createElement("span");
    chevron.className = "custom-select-chevron";
    chevron.setAttribute("aria-hidden", "true");
    this.trigger.append(this.valueText, chevron);
    this.list = document.createElement("div");
    this.list.className = "custom-select-list";
    this.list.id = `${select.id}-list`;
    this.list.setAttribute("role", "listbox");
    const label =
      select.getAttribute("aria-label") ??
      select
        .closest(".field")
        ?.querySelector<HTMLElement>(".label")
        ?.textContent?.trim() ??
      select.id;
    this.trigger.setAttribute("aria-label", label);
    this.list.setAttribute("aria-label", label);

    select.parentElement!.insertBefore(this.wrapper, select);
    this.wrapper.append(this.trigger, this.list, select);
    select.classList.add("custom-select-source");
    select.tabIndex = -1;
    select.setAttribute("aria-hidden", "true");
    this.render();

    this.trigger.addEventListener("click", () => this.setOpen(!this.open));
    this.trigger.addEventListener("keydown", (event) =>
      this.onTriggerKey(event),
    );
    this.list.addEventListener("keydown", (event) => this.onListKey(event));
    this.list.addEventListener("click", (event) => {
      const option = (event.target as HTMLElement).closest<HTMLButtonElement>(
        "[role=option]",
      );
      if (!option) return;
      this.choose(option.dataset.value ?? "");
    });
    select.addEventListener("change", () => this.render());
    document.addEventListener("pointerdown", (event) => {
      if (!this.wrapper.contains(event.target as Node)) this.setOpen(false);
    });
    window.addEventListener("resize", () => this.positionList());
    this.wrapper
      .closest(".popover")
      ?.addEventListener("scroll", () => this.positionList());
  }

  refresh() {
    this.render();
  }

  private render() {
    const selected = [...this.select.options].find(
      (option) => option.value === this.select.value,
    );
    this.valueText.textContent =
      selected?.textContent?.trim() ?? "Choose an option";
    this.trigger.disabled = this.select.disabled;
    this.list.replaceChildren(
      ...[...this.select.options].map((option) => {
        const row = document.createElement("button");
        row.type = "button";
        row.className = "custom-select-option";
        row.setAttribute("role", "option");
        row.setAttribute("aria-selected", String(option.selected));
        row.disabled = option.disabled;
        row.dataset.value = option.value;
        const check = document.createElement("span");
        check.className = "custom-select-check";
        check.setAttribute("aria-hidden", "true");
        check.textContent = option.selected ? "✓" : "";
        const label = document.createElement("span");
        label.textContent = option.textContent?.trim() ?? "";
        row.append(check, label);
        return row;
      }),
    );
  }

  private setOpen(open: boolean) {
    this.open = open;
    this.trigger.setAttribute("aria-expanded", String(open));
    this.list.hidden = !open;
    if (!open) return;
    this.render();
    this.positionList();
    this.list
      .querySelector<HTMLButtonElement>('[aria-selected="true"]')
      ?.focus();
  }

  private positionList() {
    if (!this.open) return;
    const rect = this.trigger.getBoundingClientRect();
    const wanted = Math.min(
      280,
      Math.max(96, this.select.options.length * 40 + 8),
    );
    const below = window.innerHeight - rect.bottom - 12;
    const above = rect.top - 12;
    const openAbove = below < Math.min(wanted, 200) && above > below;
    const height = Math.max(96, Math.min(wanted, openAbove ? above : below));
    this.list.style.left = `${rect.left}px`;
    this.list.style.width = `${rect.width}px`;
    this.list.style.maxHeight = `${height}px`;
    this.list.style.top = openAbove
      ? `${Math.max(8, rect.top - height - 4)}px`
      : `${rect.bottom + 4}px`;
  }

  private choose(value: string) {
    if (this.select.value !== value) {
      this.select.value = value;
      this.select.dispatchEvent(new Event("change", { bubbles: true }));
    }
    this.setOpen(false);
    this.trigger.focus();
  }

  private onTriggerKey(event: KeyboardEvent) {
    if (
      event.key === "ArrowDown" ||
      event.key === "ArrowUp" ||
      event.key === " "
    ) {
      event.preventDefault();
      this.setOpen(true);
      if (event.key === "ArrowUp")
        this.list
          .querySelector<HTMLButtonElement>("[role=option]:last-child")
          ?.focus();
    }
  }

  private onListKey(event: KeyboardEvent) {
    const options = [
      ...this.list.querySelectorAll<HTMLButtonElement>(
        "[role=option]:not(:disabled)",
      ),
    ];
    const current = options.indexOf(
      document.activeElement as HTMLButtonElement,
    );
    let next = current;
    if (event.key === "ArrowDown")
      next = Math.min(options.length - 1, current + 1);
    else if (event.key === "ArrowUp") next = Math.max(0, current - 1);
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = options.length - 1;
    else if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      (document.activeElement as HTMLButtonElement).click();
      return;
    } else if (event.key === "Escape") {
      event.preventDefault();
      this.setOpen(false);
      this.trigger.focus();
      return;
    } else if (event.key === "Tab") {
      this.setOpen(false);
      return;
    } else return;
    event.preventDefault();
    options[next]?.focus();
  }
}

const customSelects = new Map<string, CustomSelect>();
function installCustomSelects() {
  document
    .querySelectorAll<HTMLSelectElement>(".popover select")
    .forEach((select) => {
      customSelects.set(select.id, new CustomSelect(select));
    });
}

const appearanceSelect = $<HTMLSelectElement>("#set-appearance");
const savedAppearance = localStorage.getItem("darling.appearance");
appearanceSelect.value = ["system", "light", "dark"].includes(
  savedAppearance ?? "",
)
  ? savedAppearance!
  : "system";
if (appearanceSelect.value === "system")
  document.documentElement.removeAttribute("data-appearance");
else document.documentElement.dataset.appearance = appearanceSelect.value;
appearanceSelect.addEventListener("change", () => {
  const value = appearanceSelect.value;
  if (value === "system")
    document.documentElement.removeAttribute("data-appearance");
  else document.documentElement.dataset.appearance = value;
  localStorage.setItem("darling.appearance", value);
});

// ------------------------------------------------------------------ state

const ui = {
  listening: false,
  /** Listening in the window after a reply (no wake word needed). */
  followUp: false,
  transcribing: false,
  busy: false,
  streaming: false,
  speaking: false,
  confirming: false,
  /** The sheet up is a question from Darling, not an authorization. */
  asking: false,
  /** No AI provider at all (no key, no local model). */
  noBrain: false,
  online: true,
  localModel: null as string | null,
};

document.documentElement.dataset.platform = /Mac/i.test(navigator.platform)
  ? "mac"
  : /Win/i.test(navigator.platform)
    ? "windows"
    : "linux";

const reactor = new Reactor($<HTMLCanvasElement>("#reactor"));
const seasonFx = new SeasonFx($<HTMLCanvasElement>("#season-fx"));

function applySeason(season: Season) {
  if (season === "none") delete document.documentElement.dataset.season;
  else document.documentElement.dataset.season = season;
  reactor.setSeason(season);
  seasonFx.setSeason(season);
  const logoSrc = season === "none" ? "logo.svg" : `logo-${season}.svg`;
  const iconHref = season === "none" ? "favicon.svg" : `favicon-${season}.svg`;
  document
    .querySelectorAll<HTMLImageElement>(".brand-logo, .onboard-logo")
    .forEach((img) => {
      if (img.getAttribute("src") !== logoSrc) img.src = logoSrc;
    });
  const link = document.querySelector<HTMLLinkElement>('link[rel="icon"]');
  if (link && link.getAttribute("href") !== iconHref) link.href = iconHref;
}
applySeason(resolveSeason("auto"));
const statusEl = $("#status");
const statusText = $("#status-text");
const stateLabel = $("#state-label");
const micBtn = $<HTMLButtonElement>("#btn-mic");
const replyEl = $("#reply");
const heardEl = $("#heard");
const input = $<HTMLInputElement>("#ask-input");

let lastStateLabel = "";
let labelSwap = 0;

function refreshState() {
  let s: ReactorState = "idle";
  let label = "Standing by";
  let pill = ui.online ? "Online" : "Offline";
  let pillState = ui.online ? "online" : "offline";
  if (ui.noBrain) {
    s = "offline";
    label = "No AI provider";
  } else if (!ui.online && !ui.localModel && !ui.busy) {
    s = "offline";
    label = "Offline · local commands only";
  } else if (ui.confirming && ui.asking) {
    // A question isn't a risk: the reactor stays calm while the sheet asks.
    s = "idle";
    label = "Waiting for your answer";
    pill = "Question";
    pillState = "busy";
  } else if (ui.confirming) {
    s = "alert";
    label = "Awaiting authorization";
    pill = "Authorization";
    pillState = "alert";
  } else if (ui.listening) {
    s = "listening";
    label = ui.followUp ? "Your turn" : "Listening";
    pill = "Listening";
    pillState = "busy";
  } else if (ui.transcribing) {
    s = "thinking";
    label = "Transcribing";
    pill = "Transcribing";
    pillState = "busy";
  } else if (ui.speaking) {
    s = "speaking";
    label = "Speaking";
    pillState = "busy";
  } else if (ui.busy) {
    s = "thinking";
    label = ui.streaming ? "Responding" : "Working";
    pill = "Working";
    pillState = "busy";
  }
  reactor.setState(s);
  if (label !== lastStateLabel) {
    lastStateLabel = label;
    const id = ++labelSwap;
    if (!stateLabel.textContent) {
      stateLabel.textContent = label;
    } else {
      // Cross-fade the label instead of snapping its width mid-air.
      stateLabel.classList.add("swap");
      window.setTimeout(
        () => {
          if (id !== labelSwap) return;
          stateLabel.textContent = label;
          stateLabel.classList.remove("swap");
        },
        prefersReducedMotion() ? 0 : 90,
      );
    }
  }
  stateLabel.dataset.state = s;
  if (statusText.textContent !== pill) statusText.textContent = pill;
  statusEl.dataset.state = pillState;
  micBtn.dataset.state = ui.listening
    ? "listening"
    : ui.transcribing
      ? "transcribing"
      : "";
  micBtn.setAttribute("aria-pressed", String(ui.listening));
  micBtn.setAttribute(
    "aria-label",
    ui.listening ? "Stop listening" : "Start listening",
  );
  $<HTMLButtonElement>("#btn-stop").hidden = !(
    ui.busy ||
    ui.speaking ||
    ui.transcribing
  );
  refreshWakeChip();
}

// ------------------------------------------------------------------ toast

let toastTimer = 0;
function toast(msg: string, error = false) {
  const t = $("#toast");
  t.textContent = msg;
  t.classList.toggle("error", error);
  t.setAttribute("role", error ? "alert" : "status");
  const entering = t.hidden;
  t.hidden = false;
  if (entering) place(t, { opacity: 0, y: 10 }, true);
  springTo(t, {
    opacity: 1,
    y: 0,
    centered: true,
    response: 0.38,
    damping: 0.9,
  });
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(
    () => {
      springTo(t, {
        opacity: 0,
        y: 8,
        centered: true,
        response: 0.3,
        onDone: () => (t.hidden = true),
      });
    },
    error ? 6000 : 3200,
  );
}

// ------------------------------------------------------------------ clock

function tickClock() {
  const d = new Date();
  $("#clock-time").textContent = d.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
  $("#clock-date").textContent = d.toLocaleDateString([], {
    weekday: "short",
    day: "numeric",
    month: "short",
  });
}
tickClock();
setInterval(tickClock, 1000);

// ------------------------------------------------------------------ telemetry

const CIRC = 2 * Math.PI * 32;
const rings = new Map<
  string,
  {
    el: HTMLElement;
    spring: Spring;
    label: HTMLElement;
    circle: SVGCircleElement;
  }
>();
document.querySelectorAll<HTMLElement>(".ring").forEach((el) => {
  rings.set(el.dataset.key!, {
    el,
    spring: new Spring(0, { response: 0.7 }),
    label: el.querySelector("b")!,
    circle: el.querySelector(".value")!,
  });
});

let ringsLast = 0;
function animateRings(now = performance.now()) {
  const dt = ringsLast
    ? Math.min(0.05, Math.max(0.001, (now - ringsLast) / 1000))
    : 1 / 60;
  ringsLast = now;
  let moving = false;
  for (const r of rings.values()) {
    const v = r.spring.step(dt);
    r.circle.style.strokeDashoffset = String(
      CIRC * (1 - Math.max(0, Math.min(100, v)) / 100),
    );
    r.label.textContent = String(Math.round(Math.max(0, v)));
    if (!r.spring.settled) moving = true;
  }
  if (moving) requestAnimationFrame(animateRings);
  else {
    ringsAnimating = false;
    ringsLast = 0;
  }
}
let ringsAnimating = false;

const fmtRate = (kbs: number) =>
  kbs >= 1024 ? `${(kbs / 1024).toFixed(1)} MB/s` : `${Math.round(kbs)} KB/s`;

function applyStats(s: Stats) {
  for (const [key, v] of [
    ["cpu", s.cpu],
    ["ram", s.ram],
    ["disk", s.disk],
  ] as const) {
    const r = rings.get(key);
    if (!r) continue;
    r.spring.target = v;
    r.el.classList.toggle("hot", v >= 85);
  }
  if (!ringsAnimating) {
    ringsAnimating = true;
    requestAnimationFrame(animateRings);
  }
  $("#ro-mem").textContent =
    `${s.ram_used_gb.toFixed(1)} / ${s.ram_total_gb.toFixed(1)} GB`;
  $("#ro-disk").textContent = `${Math.round(s.disk_free_gb)} GB`;
  const netEl = $("#ro-net");
  netEl.classList.add("net-readout");
  const mkRate = (icon: IconName, rate: string) => {
    const span = document.createElement("span");
    span.className = "net-pair";
    span.append(svgIcon(icon), document.createTextNode(rate));
    return span;
  };
  netEl.replaceChildren(
    mkRate("arrowDown", fmtRate(s.down_kbs)),
    mkRate("arrowUp", fmtRate(s.up_kbs)),
  );
  $("#ro-load").textContent = `${s.load.toFixed(2)} · ${s.cores} cores`;
  const h = s.uptime_h;
  $("#ro-up").textContent =
    h >= 24
      ? `${Math.floor(h / 24)}d ${Math.round(h % 24)}h`
      : `${Math.floor(h)}h ${Math.round((h % 1) * 60)}m`;
  const bat = $("#battery");
  if (s.battery) {
    const status =
      s.battery.status === "Not charging" ? "Plugged in" : s.battery.status;
    $("#bat-text").textContent = `${s.battery.percent}% · ${status}`;
    $("#bat-fill").style.transform = `scaleX(${s.battery.percent / 100})`;
    bat.classList.toggle(
      "low",
      s.battery.percent <= 20 && s.battery.status !== "Charging",
    );
  } else {
    $("#bat-text").textContent = "AC power";
    $("#bat-fill").style.transform = "scaleX(1)";
  }
  if (s.volume)
    sliders.volume.show(
      s.volume.muted ? 0 : s.volume.percent,
      s.volume.muted ? "Muted" : undefined,
    );
  if (s.brightness != null) sliders.brightness.show(s.brightness);
}

async function pollStats() {
  try {
    applyStats(await backend.invoke<Stats>("stats"));
  } catch (e) {
    console.warn("stats", e);
  }
  setTimeout(pollStats, 1500);
}

// ------------------------------------------------------------------ sliders (direct manipulation)

/** Progressive resistance past a boundary: the further you drag, the less the knob follows. */
function rubberband(
  overshoot: number,
  dimension: number,
  constant = 0.55,
): number {
  return (
    (overshoot * dimension * constant) / (dimension + constant * overshoot)
  );
}

class Slider {
  private value = 0;
  private dragging = false;
  private hovered = false;
  private pointerId = -1;
  private startValue = 0;
  private overshoot = 0;
  private samples: { x: number; t: number }[] = [];
  private inflight = false;
  private queued: number | null = null;
  private sendTimer = 0;
  private lastSent = 0;
  private returnRaf = 0;
  private readonly over = new Spring(0, { damping: 0.82, response: 0.32 });
  private readonly fill: HTMLElement;
  private readonly knob: HTMLElement;
  private readonly out: HTMLElement;
  private readonly track: HTMLElement;

  constructor(
    private el: HTMLElement,
    private command: "set_volume" | "set_brightness",
    private min: number,
  ) {
    this.fill = el.querySelector(".fill")!;
    this.knob = el.querySelector(".knob")!;
    this.out = el.querySelector("[data-out]")!;
    this.track = el.querySelector(".track-ui")!;
    el.tabIndex = 0;
    el.setAttribute("role", "slider");
    el.setAttribute("aria-valuemin", String(min));
    el.setAttribute("aria-valuemax", "100");
    el.addEventListener("pointerenter", () => {
      this.hovered = true;
      this.applyKnob();
    });
    el.addEventListener("pointerleave", () => {
      this.hovered = false;
      this.applyKnob();
    });
    el.addEventListener("pointerdown", (e) => {
      if (e.pointerType === "mouse" && e.button !== 0) return;
      try {
        el.setPointerCapture(e.pointerId);
      } catch {
        /* capture is best-effort */
      }
      this.pointerId = e.pointerId;
      this.cancelReturn();
      this.dragging = true;
      this.startValue = this.value;
      this.samples = [{ x: e.clientX, t: performance.now() }];
      el.classList.add("dragging");
      this.fromPointer(e.clientX);
    });
    el.addEventListener("pointermove", (e) => {
      if (!this.dragging || e.pointerId !== this.pointerId) return;
      const now = performance.now();
      this.samples.push({ x: e.clientX, t: now });
      this.samples = this.samples.filter((s) => now - s.t < 120);
      this.fromPointer(e.clientX);
    });
    const end = (e: PointerEvent) => {
      if (!this.dragging || e.pointerId !== this.pointerId) return;
      this.dragging = false;
      this.pointerId = -1;
      el.classList.remove("dragging");
      this.settleOvershoot();
      this.send(this.value, true);
    };
    el.addEventListener("pointerup", end);
    el.addEventListener("pointercancel", (e) => {
      if (!this.dragging || e.pointerId !== this.pointerId) return;
      this.dragging = false;
      this.pointerId = -1;
      el.classList.remove("dragging");
      this.settleOvershoot();
      this.render(this.startValue);
      this.send(this.startValue, true);
    });
    el.addEventListener("keydown", (e) => {
      const step =
        e.key === "ArrowRight" || e.key === "ArrowUp"
          ? 5
          : e.key === "ArrowLeft" || e.key === "ArrowDown"
            ? -5
            : e.key === "PageUp"
              ? 10
              : e.key === "PageDown"
                ? -10
                : 0;
      let v: number | null = null;
      if (step) v = Math.max(this.min, Math.min(100, this.value + step));
      else if (e.key === "Home") v = this.min;
      else if (e.key === "End") v = 100;
      if (v === null) return;
      e.preventDefault();
      this.render(v);
      this.send(v);
    });
  }

  private fromPointer(x: number) {
    const r = this.track.getBoundingClientRect();
    const width = Math.max(1, r.width);
    const raw = (x - r.left) / width;
    this.overshoot =
      raw < 0
        ? -rubberband(-raw * width, width)
        : raw > 1
          ? rubberband((raw - 1) * width, width)
          : 0;
    this.render(Math.max(this.min, Math.min(100, Math.round(raw * 100))));
    this.send(this.value);
  }

  private velocity(): number {
    const s = this.samples;
    if (s.length < 2) return 0;
    const a = s[0]!;
    const b = s[s.length - 1]!;
    const dt = (b.t - a.t) / 1000;
    return dt > 0.02 ? (b.x - a.x) / dt : 0;
  }

  /** The knob springs home from past-the-end with the flick's own velocity — no seam, no brick wall. */
  private settleOvershoot() {
    cancelAnimationFrame(this.returnRaf);
    this.returnRaf = 0;
    if (Math.abs(this.overshoot) < 0.5) {
      this.overshoot = 0;
      this.applyKnob();
      return;
    }
    this.over.value = this.overshoot;
    this.over.velocity = this.velocity();
    this.over.target = 0;
    this.el.classList.add("settling");
    let last = performance.now();
    const frame = (now: number) => {
      const dt = Math.min(0.05, Math.max(0.001, (now - last) / 1000));
      last = now;
      this.overshoot = this.over.step(dt);
      this.applyKnob();
      if (!this.over.settled && !this.dragging) {
        this.returnRaf = requestAnimationFrame(frame);
      } else {
        this.overshoot = 0;
        this.applyKnob();
        this.el.classList.remove("settling");
        this.returnRaf = 0;
      }
    };
    this.returnRaf = requestAnimationFrame(frame);
  }

  private cancelReturn() {
    cancelAnimationFrame(this.returnRaf);
    this.returnRaf = 0;
    this.el.classList.remove("settling");
  }

  private applyKnob() {
    const scale = this.dragging || this.hovered ? 1.18 : 1;
    this.knob.style.transform = `translateX(${this.overshoot}px) scale(${scale})`;
  }

  private render(v: number, label?: string) {
    this.value = v;
    this.fill.style.transform = `scaleX(${v / 100})`;
    this.knob.style.left = `${v}%`;
    this.out.textContent = label ?? `${v}%`;
    this.el.setAttribute("aria-valuenow", String(v));
    this.el.setAttribute("aria-valuetext", label ?? `${v} percent`);
    this.applyKnob();
  }

  /** Backend readback; ignored while the user is dragging so the knob never fights the finger. */
  show(v: number, label?: string) {
    if (!this.dragging && !this.inflight && this.queued === null)
      this.render(v, label);
  }

  /** Live values are coalesced to ~70 ms so a drag stays responsive without flooding the backend. */
  private send(v: number, immediate = false) {
    this.queued = v;
    if (this.inflight) return;
    const wait = immediate
      ? 0
      : Math.max(0, 70 - (performance.now() - this.lastSent));
    if (wait === 0) {
      void this.flush();
    } else {
      clearTimeout(this.sendTimer);
      this.sendTimer = window.setTimeout(() => void this.flush(), wait);
    }
  }

  private async flush() {
    if (this.inflight || this.queued === null) return;
    const v = this.queued;
    this.queued = null;
    this.inflight = true;
    this.lastSent = performance.now();
    try {
      await backend.invoke(this.command, { percent: v });
    } catch (e) {
      toast(String(e), true);
    } finally {
      this.inflight = false;
      if (this.queued !== null && this.queued !== v) void this.flush();
    }
  }
}

const sliders = {
  volume: new Slider($('.slider[data-kind="volume"]'), "set_volume", 0),
  brightness: new Slider(
    $('.slider[data-kind="brightness"]'),
    "set_brightness",
    1,
  ),
};

// ------------------------------------------------------------------ activity feed

const feed = $("#feed");
const TOOL_LABELS: Record<string, string> = {
  system_status: "Read telemetry",
  find_apps: "Searched apps",
  open_app: "Open app",
  list_windows: "Listed windows",
  focus_window: "Focus window",
  window_action: "Window",
  set_volume: "Volume",
  set_brightness: "Brightness",
  media: "Media",
  open_url: "Open link",
  open_path: "Open",
  web_search: "Web search",
  look_at_screen: "Looked at screen",
  take_screenshot: "Screenshot",
  type_text: "Typed text",
  press_keys: "Pressed keys",
  clipboard: "Clipboard",
  notify: "Notification",
  set_timer: "Timer",
  list_dir: "Listed folder",
  read_file: "Read file",
  write_file: "Write file",
  run_shell: "Shell",
  processes: "Processes",
  kill_process: "End process",
  network: "Network",
  power: "Power",
  memory: "Memory",
  delegate: "Deep team",
  dispatch: "Sub-agents",
  agents: "Background agents",
  ocr: "OCR",
  process: "Background process",
  ask_user: "Question",
  apply_patch: "Patch files",
  make_image: "Made picture",
  inspect_media: "Watched / listened",
  translate: "Translated",
  predict: "Predicted",
  edit_file: "Edit file",
  search_files: "Searched files",
  find_files: "Found files",
  skills: "Skill",
  mcp: "MCP",
};

const PHASE_LABELS: Record<string, string> = {
  planning: "Planning",
  scouting: "Scouting",
  coding: "Coding",
  working: "Working",
  reviewing: "Reviewing",
  fixing: "Fixing",
  dispatching: "Dispatching",
};

/** Delivery tags like [laugh] are for the voice; the screen never shows them. */
const TAG = /\[[a-z][a-z ]{1,24}\]\s?/g;
const stripTags = (t: string) =>
  t.replace(TAG, "").replace(/\s+([.,!?])/g, "$1");

const now = () =>
  new Date().toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });

function argHint(name: string, a: Record<string, unknown>): string {
  const v =
    a.task ??
    a.name ??
    a.server ??
    a.query ??
    a.pattern ??
    a.url ??
    a.path ??
    a.command ??
    a.action ??
    a.keys ??
    a.label ??
    a.question ??
    (a.percent != null
      ? `${a.percent}%`
      : a.change != null
        ? `${Number(a.change) > 0 ? "+" : ""}${a.change}%`
        : a.mute != null
          ? a.mute
            ? "mute"
            : "unmute"
          : "");
  if (name === "process" && a.action !== "start")
    return `${String(a.action ?? "")} ${String(a.id ?? "")}`.trim();
  return name === "type_text"
    ? `${String(a.text ?? "").length} characters`
    : String(v ?? "");
}

function feedIconName(
  kind: "user" | "tool" | "reply",
  state: string,
  toolName?: string,
): IconName {
  if (state === "fail") return "x";
  if (state === "declined") return "alert";
  if (kind === "user") return "chevronRight";
  if (kind === "reply") return "sparkle";
  if (state === "ok") return "check";
  return iconForTool(toolName ?? "");
}

function addFeed(
  kind: "user" | "tool" | "reply",
  what: string,
  detail = "",
  state = "ok",
  id?: string,
  toolName?: string,
) {
  // Only follow the bottom if the user is already there — never steal their scroll position.
  const nearBottom =
    feed.scrollHeight - feed.scrollTop - feed.clientHeight < 90;
  const li = document.createElement("li");
  li.dataset.kind = kind;
  li.dataset.state = state;
  if (id) li.dataset.id = id;
  if (toolName) li.dataset.tool = toolName;
  const iconWrap = document.createElement("span");
  iconWrap.className = "feed-icon";
  iconWrap.append(svgIcon(feedIconName(kind, state, toolName)));
  const whatEl = document.createElement("span");
  whatEl.className = "what";
  whatEl.textContent = what;
  const timeEl = document.createElement("time");
  timeEl.textContent = now();
  const detailEl = document.createElement("span");
  detailEl.className = "detail";
  detailEl.textContent = detail;
  li.append(iconWrap, whatEl, timeEl, detailEl);
  feed.append(li);
  while (feed.children.length > (nearBottom ? 120 : 240))
    feed.firstElementChild?.remove();
  if (nearBottom)
    feed.scrollTo({
      top: feed.scrollHeight,
      behavior: prefersReducedMotion() ? "auto" : "smooth",
    });
  return li;
}

// ------------------------------------------------------------------ dialogue

function setHeard(text: string) {
  if (heardEl.textContent !== text) heardEl.textContent = text;
}

/** Holds back a streamed "[tag" until it closes, so tags never flash on screen. */
let pendingTag = "";

function startReply() {
  pendingTag = "";
  replyEl.textContent = "";
  replyEl.classList.remove("error");
  replyEl.classList.add("streaming");
}

function appendReply(raw: string) {
  let text = "";
  for (const ch of pendingTag + raw) {
    if (pendingTag || ch === "[") {
      pendingTag = pendingTag.startsWith("[") ? pendingTag + ch : ch;
      if (ch === "]" || pendingTag.length > 26) {
        // A finished tag disappears; anything else that only looked like one is shown.
        if (!/^\[[a-z][a-z ]{1,24}\]$/.test(pendingTag)) text += pendingTag;
        pendingTag = "";
      }
      continue;
    }
    text += ch;
  }
  pendingTag = pendingTag.startsWith("[") ? pendingTag : "";
  // A removed opening tag leaves its trailing space; a reply never starts with one.
  if (!replyEl.textContent) text = text.trimStart();
  if (!text) return;
  const nearBottom =
    replyEl.scrollHeight - replyEl.scrollTop - replyEl.clientHeight < 40;
  const span = document.createElement("span");
  span.className = "word";
  span.textContent = text;
  replyEl.append(span);
  if (nearBottom) replyEl.scrollTop = replyEl.scrollHeight;
}

function finishReply(text: string, error = false) {
  replyEl.classList.remove("streaming");
  replyEl.classList.toggle("error", error);
  pendingTag = "";
  if (error || !replyEl.textContent?.trim())
    replyEl.textContent = stripTags(text);
}

/** The deep team's current phase row, finished when the next phase starts. */
let phaseRow: HTMLElement | null = null;
function closePhase(state = "ok") {
  if (phaseRow) {
    phaseRow.dataset.state = state;
    const icon = phaseRow.querySelector(".feed-icon");
    if (icon) {
      icon.replaceChildren(
        svgIcon(feedIconName("tool", state, phaseRow.dataset.tool)),
      );
    }
  }
  phaseRow = null;
}

/** The request's checklist (the team's plan, or the model's own list): one feed row per
 *  request, updated in place as steps are ticked off. */
function showChecklist(turn: number, items: CheckItem[], title?: string) {
  let li = feed.querySelector<HTMLElement>(`li[data-list="${turn}"]`);
  if (!li) {
    li = addFeed("tool", title ?? "Checklist", "", "run");
    li.dataset.list = String(turn);
    li.dataset.kind = "list";
    const steps = document.createElement("ol");
    steps.className = "steps";
    li.querySelector(".detail")!.replaceWith(steps);
  } else if (title) {
    li.querySelector(".what")!.textContent = title;
  }
  const live = items.filter((i) => i.status !== "cancelled");
  const done = live.filter((i) => i.status === "completed").length;
  li.querySelector("time")!.textContent = `${done}/${live.length}`;
  li.dataset.state = live.length && done === live.length ? "ok" : "run";
  const steps = li.querySelector<HTMLOListElement>(".steps")!;
  steps.replaceChildren(
    ...items.map((i) => {
      const row = document.createElement("li");
      row.dataset.status = i.status;
      const iconName: IconName =
        i.status === "completed"
          ? "check"
          : i.status === "in_progress"
            ? "circleDot"
            : i.status === "cancelled"
              ? "slash"
              : "circle";
      const label = document.createElement("span");
      label.textContent = i.content;
      row.append(svgIcon(iconName, "step-icon"), label);
      return row;
    }),
  );
  steps.setAttribute(
    "aria-label",
    `${done} of ${live.length} steps done` +
      (items.some((i) => i.status === "in_progress")
        ? `, working on ${items.find((i) => i.status === "in_progress")!.content}`
        : ""),
  );
}

/** A finished or failed request leaves no step looking busy. */
function settleChecklist(turn: number, state: string) {
  const li = feed.querySelector<HTMLElement>(`li[data-list="${turn}"]`);
  if (li && li.dataset.state === "run") li.dataset.state = state;
}

// ------------------------------------------------------------------ agent events

let currentTurn = 0;
backend.listen<AgentEvent>("agent", (e) => {
  if (e.kind === "cancelled") {
    closePhase("declined");
    ui.busy = ui.streaming = false;
    finishReply(replyEl.textContent || "Cancelled.");
    refreshState();
    return;
  }
  if (e.kind !== "start" && e.turn !== currentTurn) return; // stale events from a cancelled turn
  switch (e.kind) {
    case "start":
      currentTurn = e.turn;
      closePhase();
      ui.busy = true;
      ui.streaming = false;
      startReply();
      break;
    case "token":
      ui.streaming = true;
      appendReply(e.text);
      break;
    case "retract":
      ui.streaming = false;
      replyEl.textContent = "";
      break;
    case "tool_start":
      if (e.name === "checklist") break; // shown as the checklist row itself
      addFeed(
        "tool",
        TOOL_LABELS[e.name] ?? e.name,
        argHint(e.name, e.args),
        "run",
        e.id,
        e.name,
      );
      break;
    case "tool_end": {
      if (e.name === "checklist") break;
      const li = feed.querySelector<HTMLElement>(
        `li[data-id="${CSS.escape(e.id)}"]`,
      );
      const state =
        e.summary === "Declined" ? "declined" : e.ok ? "ok" : "fail";
      if (li) {
        li.dataset.state = state;
        const icon = li.querySelector(".feed-icon");
        if (icon)
          icon.replaceChildren(svgIcon(feedIconName("tool", state, e.name)));
        const d = li.querySelector(".detail")!;
        if (!e.ok || e.summary !== "Done") d.textContent = e.summary;
      }
      break;
    }
    case "narrate":
      break; // spoken by the shell; the tool rows already show the step
    case "phase":
      closePhase();
      phaseRow = addFeed(
        "tool",
        PHASE_LABELS[e.phase] ?? e.phase,
        e.model.replace(/:free$/, ""),
        "run",
      );
      break;
    case "plan":
      showChecklist(
        e.turn,
        e.steps.map((content, i) => ({
          id: String(i + 1),
          content,
          status: "pending",
        })),
        e.goal || "Plan",
      );
      break;
    case "checklist":
      showChecklist(e.turn, e.items);
      break;
    case "done":
      closePhase();
      settleChecklist(e.turn, "ok");
      ui.busy = ui.streaming = false;
      finishReply(e.text);
      if (e.text) addFeed("reply", stripTags(e.text), "", "ok");
      break;
    case "error":
      closePhase("fail");
      settleChecklist(e.turn, "fail");
      ui.busy = ui.streaming = false;
      finishReply(e.message, true);
      addFeed("reply", "Request failed", e.message, "fail");
      break;
  }
  refreshState();
});

backend.listen<boolean>("speech", (speaking) => {
  ui.speaking = speaking;
  refreshState();
});
backend.listen<string>("notice", (msg) => toast(msg));
backend.listen("open_setup", () => void openOnboarding("welcome"));
backend.listen<{ online: boolean; local: boolean }>("connectivity", (c) => {
  ui.online = c.online;
  refreshState();
});

// ------------------------------------------------------------------ voice

backend.listen<{
  state: string;
  text?: string;
  note?: string;
  error?: string;
  follow_up?: boolean;
}>("voice", (v) => {
  ui.listening = v.state === "listening";
  ui.followUp = ui.listening && v.follow_up === true;
  ui.transcribing = v.state === "transcribing";
  if (v.state === "listening") {
    setHeard("");
    reactor.setLevel(0);
  }
  if (v.state === "heard" && v.text) {
    setHeard(v.text);
    addFeed("user", v.text, "", "ok");
  }
  if (v.note) toast(v.note);
  if (v.error) toast(v.error, true);
  refreshState();
});

backend.listen<number>("voice_level", (lvl) => {
  reactor.setLevel(lvl);
  micBtn.style.setProperty("--lvl", lvl.toFixed(3));
});

micBtn.addEventListener("click", () => {
  void backend.invoke(ui.listening ? "voice_stop" : "voice_start");
});

// ------------------------------------------------------------------ ask

const history: string[] = [];
let historyIdx = -1;
let spoken = true;

const sendBtn = $<HTMLButtonElement>("#btn-send");
$("#btn-stop").addEventListener("click", () => {
  void backend.invoke("cancel");
});
function syncSend() {
  sendBtn.disabled = !input.value.trim();
}
input.addEventListener("input", syncSend);

$<HTMLFormElement>("#ask-form").addEventListener("submit", async (ev) => {
  ev.preventDefault();
  const text = input.value.trim();
  if (!text) return;
  history.push(text);
  historyIdx = -1;
  input.value = "";
  sendBtn.disabled = true;
  setHeard(text);
  addFeed("user", text, "", "ok");
  try {
    await backend.invoke("ask", { text, spoken });
  } catch (e) {
    toast(String(e), true);
  }
});

input.addEventListener("keydown", (e) => {
  if (e.key === "ArrowUp" && history.length) {
    e.preventDefault();
    historyIdx =
      historyIdx < 0 ? history.length - 1 : Math.max(0, historyIdx - 1);
    input.value = history[historyIdx] ?? "";
    syncSend();
  } else if (e.key === "ArrowDown" && historyIdx >= 0) {
    e.preventDefault();
    historyIdx = historyIdx + 1 >= history.length ? -1 : historyIdx + 1;
    input.value = historyIdx < 0 ? "" : (history[historyIdx] ?? "");
    syncSend();
  }
});

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && !settings.hidden) {
    toggleSettings(false);
    return;
  }
  if (!onboard.hidden || keysOpen()) return;
  if (
    e.key === "Escape" &&
    !ui.confirming &&
    (ui.busy || ui.speaking || ui.listening)
  ) {
    e.preventDefault();
    if (ui.listening) void backend.invoke("voice_stop");
    else void backend.invoke("cancel");
  } else if (e.key === "Escape" && !ui.confirming && dismissPeek()) {
    e.preventDefault();
  } else if (e.key === "Escape" && !ui.confirming && mediaOpen()) {
    e.preventDefault();
    closeMedia();
  } else if (
    e.key === "/" &&
    document.activeElement !== input &&
    !ui.confirming
  ) {
    e.preventDefault();
    input.focus();
  }
});

// ------------------------------------------------------------------ preferences

let prefs: Prefs | null = null;
const voiceBtn = $<HTMLButtonElement>("#btn-voice");
const adminBtn = $<HTMLButtonElement>("#btn-admin");
const wakeChip = $("#wake-chip");

async function savePrefs(
  patch: Partial<
    Pick<
      Prefs,
      | "name"
      | "voice"
      | "wake_word"
      | "wake_sensitivity"
      | "autopilot"
      | "learning"
      | "proactive"
      | "follow_up"
      | "duck_audio"
      | "spoken"
      | "onboarded"
      | "mic"
      | "language"
      | "start_at_login"
      | "persona"
      | "uncensored"
      | "panels"
      | "theme"
      | "auto_update"
    >
  > & { vocabulary?: string },
) {
  try {
    applyPrefs(await backend.invoke<Prefs>("save_prefs", { patch }));
  } catch (e) {
    toast(String(e), true);
  }
}

/** The selected segment's pill springs to its new home and can be re-targeted mid-flight. */
class Segmented {
  private x = new Spring(0, { damping: 0.9, response: 0.38 });
  private raf = 0;
  private last = 0;
  private readonly thumb: HTMLElement;

  constructor(private group: HTMLElement) {
    this.thumb = group.querySelector(".seg-thumb")!;
    group.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      const buttons = [...group.querySelectorAll<HTMLButtonElement>("button")];
      const i = buttons.findIndex(
        (b) => b.getAttribute("aria-checked") === "true",
      );
      if (i < 0) return;
      e.preventDefault();
      const next =
        buttons[
          (i + (e.key === "ArrowRight" ? 1 : -1) + buttons.length) %
            buttons.length
        ]!;
      next.click();
      next.focus();
    });
  }

  /** Measure and move the thumb. No-ops while hidden (nothing to measure yet). */
  sync(animate: boolean) {
    const sel = this.group.querySelector<HTMLButtonElement>(
      'button[aria-checked="true"]',
    );
    if (!sel || sel.offsetWidth === 0) return;
    this.thumb.style.width = `${sel.offsetWidth}px`;
    const target = sel.offsetLeft;
    if (!animate || prefersReducedMotion()) {
      cancelAnimationFrame(this.raf);
      this.raf = 0;
      this.x.snap(target);
      this.apply();
      this.thumb.style.opacity = "1";
      return;
    }
    this.x.target = target;
    if (!this.raf) {
      this.last = performance.now();
      this.raf = requestAnimationFrame(this.frame);
    }
  }

  private frame = (now: number) => {
    this.raf = 0;
    const dt = Math.min(0.05, Math.max(0.001, (now - this.last) / 1000));
    this.last = now;
    this.x.step(dt);
    this.apply();
    if (!this.x.settled) {
      this.raf = requestAnimationFrame(this.frame);
    } else {
      this.x.snap(this.x.target);
      this.apply();
    }
  };

  private apply() {
    this.thumb.style.opacity = "1";
    this.thumb.style.transform = `translateX(${this.x.value}px)`;
  }
}

const segmenteds = new Map<HTMLElement, Segmented>([
  [$("#ob-voice"), new Segmented($("#ob-voice"))],
  [$("#set-voice"), new Segmented($("#set-voice"))],
  [$("#set-wake-sens"), new Segmented($("#set-wake-sens"))],
  [$("#set-panels"), new Segmented($("#set-panels"))],
]);
window.addEventListener("resize", () =>
  segmenteds.forEach((s) => s.sync(false)),
);

function setSegmented(group: HTMLElement, voice: VoiceName) {
  group
    .querySelectorAll<HTMLButtonElement>("button")
    .forEach((b) =>
      b.setAttribute("aria-checked", String(b.dataset.voice === voice)),
    );
  segmenteds.get(group)?.sync(true);
}

function applyPrefs(p: Prefs) {
  prefs = p;
  spoken = p.spoken;
  voiceBtn.setAttribute("aria-pressed", String(p.spoken));
  voiceBtn.title = p.spoken ? "Spoken replies: on" : "Spoken replies: off";
  adminBtn.dataset.admin = p.admin ? "on" : "off";
  adminBtn.title = p.admin
    ? "Admin access is unlocked. Click to lock."
    : "Admin access is locked. Click to unlock.";
  wakeChip.hidden = !p.wake_ready || !p.wake_word;
  ui.noBrain = p.providers.length === 0;
  ui.online = p.online;
  ui.localModel = p.local_model;
  micBtn.disabled = !p.voice_input;
  if (!p.voice_input)
    micBtn.title =
      "Voice input needs a Groq or OpenAI key, or a local Whisper server (Settings > AI Providers).";
  // settings popover mirrors
  const nameEl = $<HTMLInputElement>("#set-name");
  if (document.activeElement !== nameEl) nameEl.value = p.name;
  const personaEl = $<HTMLTextAreaElement>("#set-persona");
  if (document.activeElement !== personaEl) personaEl.value = p.persona ?? "";
  setSegmented($("#set-voice"), p.voice);
  $<HTMLInputElement>("#set-wake").checked = p.wake_word;
  $<HTMLInputElement>("#set-wake").disabled = !p.wake_ready;
  $<HTMLInputElement>("#set-spoken").checked = p.spoken;
  $<HTMLInputElement>("#set-follow").checked = p.follow_up;
  $<HTMLInputElement>("#set-duck").checked = p.duck_audio ?? true;
  $<HTMLInputElement>("#set-autopilot").checked = p.autopilot;
  $<HTMLInputElement>("#set-learning").checked = p.learning;
  $<HTMLInputElement>("#set-proactive").checked = p.proactive;
  $<HTMLInputElement>("#set-login").checked = !!p.start_at_login;
  $<HTMLSelectElement>("#set-lang").value = p.language ?? "";
  const vocabEl = $<HTMLInputElement>("#set-vocab");
  if (document.activeElement !== vocabEl)
    vocabEl.value = (p.vocabulary ?? []).join(", ");
  const sens = $("#set-wake-sens");
  sens
    .querySelectorAll<HTMLButtonElement>("button")
    .forEach((b) =>
      b.setAttribute(
        "aria-checked",
        String(b.dataset.sens === p.wake_sensitivity),
      ),
    );
  segmenteds.get(sens)?.sync(true);
  const panelMode = p.panels ?? "collapsible";
  setPanelMode(panelMode);
  const panelsSeg = $("#set-panels");
  panelsSeg
    .querySelectorAll<HTMLButtonElement>("button")
    .forEach((b) =>
      b.setAttribute("aria-checked", String(b.dataset.panels === panelMode)),
    );
  segmenteds.get(panelsSeg)?.sync(true);
  const themePref: ThemePref = p.theme ?? "auto";
  $<HTMLSelectElement>("#set-theme").value = themePref;
  applySeason(p.season ?? resolveSeason(themePref));
  for (const id of ["set-mic", "set-lang", "set-theme", "set-memory-target"])
    customSelects.get(id)?.refresh();
  $<HTMLInputElement>("#set-auto-update").checked = p.auto_update !== false;
  const unc = $<HTMLInputElement>("#set-uncensored");
  unc.checked = !!p.uncensored;
  unc.disabled = !p.can_uncensor && !p.uncensored;
  const uncList = p.uncensored_providers?.length
    ? p.uncensored_providers.join(", ")
    : "";
  $("#set-uncensored-sub").textContent = uncList
    ? `Uses ${uncList} only. Safety checks still apply.`
    : p.can_uncensor
      ? "Routes only to uncensored providers. Safety checks still apply."
      : "Add an OpenUncensored, Venice, or NoTrack key in AI Providers to enable.";
  $("#set-admin-text").textContent = p.admin
    ? "Admin access unlocked"
    : "Admin access locked";
  $("#set-admin-btn").textContent = p.admin ? "Lock" : "Unlock";
  $(".set-admin").classList.toggle("on", p.admin);
  refreshState();
}
backend.listen<Prefs>("prefs", applyPrefs);

voiceBtn.addEventListener("click", () => void savePrefs({ spoken: !spoken }));

// wake chip dims while Darling is busy with voice (it isn't listening for the wake word then)
function refreshWakeChip() {
  wakeChip.dataset.state =
    ui.listening || ui.transcribing || ui.speaking ? "paused" : "on";
}

// ------------------------------------------------------------------ onboarding / admin unlock

const onboard = $("#onboard");
const obForm = $<HTMLFormElement>("#onboard-form");
const obName = $<HTMLInputElement>("#ob-name");
const obPass = $<HTMLInputElement>("#ob-pass");
const obErr = $("#ob-error");
const obGo = $<HTMLButtonElement>("#ob-go");
let obVoice: VoiceName = "female";
type ObMode = "welcome" | "unlock" | "seek" | "howto";
let obMode: ObMode = "welcome";
/** Keys were imported during the welcome: Darling restarts at the end to use them. */
let obRestart = false;
/** Resolves the promise `openOnboarding` returned. */
let obClosed: (() => void) | null = null;
/** Words a "Try saying" chip leaves for the command bar across the restart. */
const NEXT_INPUT = "darling.next-input";
/** Windows has no sudo password: admin mode asks through the Windows permission prompt. */
const onWindows = /Windows/i.test(navigator.userAgent);

async function enableWindowsAdmin() {
  applyPrefs(await backend.invoke<Prefs>("unlock_admin", { password: "" }));
  toast(
    "Admin mode on. Windows will ask your permission for each admin command.",
  );
}

/** Shows one page of the welcome card and hides the others. */
function showPage(id: string) {
  for (const page of ["ob-profile", "ob-admin", "ob-seek", "ob-howto"])
    $(`#${page}`).hidden = page !== id;
}

/** The last welcome page: how to talk to Darling, and things to try. */
function howtoCopy() {
  showPage("ob-howto");
  $("#ob-skip").hidden = true;
  $("#ob-title").textContent = prefs?.name
    ? `Here's how to use me, ${prefs.name}.`
    : "Here's how to use me.";
  $("#ob-sub").textContent = obRestart
    ? `Talk naturally. Darling restarts once to load your new keys${prefs?.admin ? ", then asks for your password again since it is never saved." : "."}`
    : "Talk naturally. Darling acts on your computer and verifies each step.";
  obGo.textContent = obRestart ? "Restart and start" : "Start";
}

// ---- the welcome's key look: find keys already on this computer and import them

type SeekStage = "ask" | "looking" | "found" | "empty";
let seekStage: SeekStage = "ask";
let seekFound: FoundKey[] = [];
const seekStatus = $("#ob-seek-status");
const seekHost = $("#ob-found");

function seekCopy() {
  showPage("ob-seek");
  seekStage = "ask";
  seekFound = [];
  $("#ob-seek-promise").hidden = false;
  seekHost.replaceChildren();
  seekStatus.textContent = "";
  seekStatus.dataset.tone = "";
  $("#ob-skip").hidden = false;
  $("#ob-skip").textContent = "Not now";
  $("#ob-title").textContent = "Want me to find your AI keys?";
  $("#ob-sub").textContent =
    "Scan local config files to import existing keys without pasting them one by one.";
  obGo.textContent = "Look for keys";
}

/** The import button counts the ticked keys. */
function syncImportLabel() {
  const list = seekHost.querySelector<HTMLElement>(".found-list");
  const n = list ? ticked(list, seekFound).length : 0;
  obGo.textContent = n ? `Import ${n} key${n === 1 ? "" : "s"}` : "Continue";
}

async function lookForKeys() {
  seekStage = "looking";
  obGo.disabled = true;
  obGo.textContent = "Looking…";
  seekStatus.textContent =
    "Scanning local config files and checking keys with providers…";
  let result: SeekResult;
  try {
    result = await seekKeys();
  } catch (e) {
    if (obMode !== "seek") return;
    seekStage = "empty";
    seekStatus.textContent = `I couldn't look just now: ${e}`;
    seekStatus.dataset.tone = "error";
    obGo.disabled = false;
    obGo.textContent = "Continue";
    return;
  }
  // Skipped while looking.
  if (obMode !== "seek") return;
  obGo.disabled = false;
  seekFound = result.keys;
  seekStatus.textContent = "";
  if (!seekFound.some((k) => !k.saved)) {
    seekStage = "empty";
    seekStatus.textContent = `${summary(result)} You can add keys in the next step or in Settings > AI Providers.`;
    $("#ob-skip").hidden = true;
    obGo.textContent = "Continue";
    return;
  }
  seekStage = "found";
  $("#ob-seek-promise").hidden = true;
  $("#ob-title").textContent = "Here's what I found.";
  $("#ob-sub").textContent = summary(result);
  $("#ob-skip").textContent = "Skip";
  const list = foundList(seekFound, syncImportLabel);
  seekHost.replaceChildren(list);
  place(list, { opacity: 0, y: 6 });
  springTo(list, { opacity: 1, y: 0, response: 0.34 });
  syncImportLabel();
}

async function importTicked() {
  const list = seekHost.querySelector<HTMLElement>(".found-list");
  const chosen = list ? ticked(list, seekFound) : [];
  if (!chosen.length) {
    turnPage("howto");
    return;
  }
  obGo.disabled = true;
  obGo.textContent = "Importing…";
  try {
    const names = await importKeys(chosen);
    obRestart = true;
    toast(`Imported ${listNames(names)}.`);
    turnPage("howto");
  } catch (e) {
    seekStatus.textContent = String(e);
    seekStatus.dataset.tone = "error";
    obGo.disabled = false;
    syncImportLabel();
  }
}

/** Welcome → key look → how-to: the card dips and comes back with the next page. */
function turnPage(mode: "seek" | "howto") {
  obMode = mode;
  const card = onboard.querySelector<HTMLElement>(".onboard")!;
  springTo(card, {
    opacity: 0,
    y: -8,
    response: 0.22,
    onDone: () => {
      (mode === "seek" ? seekCopy : howtoCopy)();
      obGo.disabled = false;
      card.scrollTop = 0;
      place(card, { opacity: 0, y: 10 });
      springTo(card, { opacity: 1, y: 0, response: 0.34 });
      obGo.focus();
    },
  });
}

/** After the welcome imported keys: restart so Darling starts using them. */
async function restartForKeys() {
  obGo.disabled = true;
  obGo.textContent = "Restarting…";
  try {
    await backend.invoke("restart_app");
  } catch (e) {
    toast(`Couldn't restart: ${e}. Restart Darling to use your keys.`, true);
    obGo.disabled = false;
    closeOnboarding();
  }
}

/** Opens the welcome (first run, or "run setup again") or the admin unlock. Resolves when
 *  the card closes. */
function openOnboarding(mode: "welcome" | "unlock"): Promise<void> {
  obMode = mode;
  const p = prefs;
  $("#ob-howto").hidden = true;
  $("#ob-seek").hidden = true;
  $("#ob-skip").hidden = false;
  $("#ob-skip").textContent = "Skip admin";
  $("#ob-profile").hidden = mode === "unlock";
  $("#ob-admin").hidden = onWindows;
  $("#ob-title").textContent =
    mode === "welcome"
      ? "Hi, I'm Darling."
      : p?.name
        ? `Welcome back, ${p.name}.`
        : "Welcome back.";
  $("#ob-sub").textContent =
    mode === "welcome"
      ? "Say “Hey Darling” anytime to talk. Set a few basics below."
      : "Unlock admin access for this session so Darling can install, update, and change system settings.";
  obName.value = p?.name ?? "";
  obVoice = p?.voice ?? "female";
  setSegmented($("#ob-voice"), obVoice);
  obPass.value = "";
  obErr.textContent = "";
  obGo.textContent = mode === "welcome" ? "Continue" : "Unlock";
  onboard.hidden = false;
  segmenteds.get($("#ob-voice"))?.sync(false);
  place(onboard, { opacity: 0 });
  springTo(onboard, { opacity: 1, response: 0.3 });
  const card = onboard.querySelector<HTMLElement>(".onboard")!;
  place(card, { opacity: 0, y: 14, scale: 0.97 });
  springTo(card, { opacity: 1, y: 0, scale: 1, response: 0.42, damping: 0.9 });
  (mode === "welcome" ? obName : obPass).focus();
  obClosed?.();
  return new Promise((r) => (obClosed = r));
}

function closeOnboarding() {
  const card = onboard.querySelector<HTMLElement>(".onboard")!;
  springTo(card, {
    opacity: 0,
    y: 10,
    scale: 0.97,
    response: 0.3,
    onDone: () => {
      onboard.hidden = true;
    },
  });
  springTo(onboard, { opacity: 0, response: 0.3 });
  obPass.value = "";
  input.focus();
  obClosed?.();
  obClosed = null;
}

$("#ob-voice").addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>(
    "button[data-voice]",
  );
  if (!b) return;
  obVoice = b.dataset.voice as VoiceName;
  setSegmented($("#ob-voice"), obVoice);
  void backend.invoke("preview_voice", { voice: obVoice });
});

async function finishWelcome() {
  if (obMode === "welcome")
    await savePrefs({
      name: obName.value.trim(),
      voice: obVoice,
      onboarded: true,
      start_at_login: $<HTMLInputElement>("#ob-login").checked,
    });
}

obForm.addEventListener("submit", async (e) => {
  e.preventDefault();
  obErr.textContent = "";
  if (obMode === "howto") {
    if (obRestart) await restartForKeys();
    else closeOnboarding();
    return;
  }
  if (obMode === "seek") {
    if (seekStage === "ask") await lookForKeys();
    else if (seekStage === "found") await importTicked();
    else if (seekStage === "empty") turnPage("howto");
    return;
  }
  const password = obPass.value;
  if (!password) {
    if (obMode === "unlock") {
      obErr.textContent = "Enter your password, or choose Skip.";
      obPass.focus();
      return;
    }
    const welcome = obMode === "welcome";
    await finishWelcome();
    if (welcome) turnPage("seek");
    else closeOnboarding();
    return;
  }
  obGo.disabled = true;
  obGo.textContent = "Checking…";
  try {
    applyPrefs(await backend.invoke<Prefs>("unlock_admin", { password }));
    const welcome = obMode === "welcome";
    await finishWelcome();
    toast("Admin access unlocked for this session.");
    if (welcome) turnPage("seek");
    else closeOnboarding();
  } catch (err) {
    obErr.textContent = String(err);
    obPass.select();
    obForm.classList.remove("shake");
    void obForm.offsetWidth;
    obForm.classList.add("shake");
  } finally {
    obGo.disabled = false;
    // turnPage() may have changed the mode while we waited.
    if ((obMode as ObMode) === "welcome" || (obMode as ObMode) === "unlock")
      obGo.textContent = obMode === "welcome" ? "Continue" : "Unlock";
  }
});

$("#ob-skip").addEventListener("click", async () => {
  if (obMode === "seek") {
    turnPage("howto");
    return;
  }
  const welcome = obMode === "welcome";
  await finishWelcome();
  if (welcome) turnPage("seek");
  else closeOnboarding();
});

// A "Try saying" chip closes the welcome and puts its words in the command bar.
$("#ob-try").addEventListener("click", (e) => {
  const chip = (e.target as HTMLElement).closest<HTMLButtonElement>(
    ".try-chip",
  );
  if (!chip) return;
  const words = chip.textContent?.trim() ?? "";
  if (obRestart) {
    // Keys were imported: restart first, and keep the words for the command bar.
    localStorage.setItem(NEXT_INPUT, words);
    void restartForKeys();
    return;
  }
  closeOnboarding();
  input.value = words;
  input.focus();
});

adminBtn.addEventListener("click", async () => {
  if (prefs?.admin) {
    applyPrefs(await backend.invoke<Prefs>("lock_admin"));
    toast("Admin access locked.");
  } else if (onWindows) await enableWindowsAdmin();
  else void openOnboarding("unlock");
});

// ------------------------------------------------------------------ settings popover

const settings = $("#settings");
function toggleSettings(open = settings.hidden) {
  const trigger = $("#btn-settings");
  if (open) {
    if (!settings.hidden) return;
    if (prefs) applyPrefs(prefs);
    settings.hidden = false;
    trigger.setAttribute("aria-expanded", "true");
    segmenteds.get($("#set-voice"))?.sync(false);
    segmenteds.get($("#set-wake-sens"))?.sync(false);
    segmenteds.get($("#set-panels"))?.sync(false);
    void syncKeysSummary();
    void syncMics();
    void refreshMemory();
    // Materializes from the gear that summoned it — and exits back the same way.
    place(settings, { opacity: 0, y: -6, scale: 0.94 });
    springTo(settings, {
      opacity: 1,
      y: 0,
      scale: 1,
      response: 0.28,
      damping: 1,
    });
  } else {
    if (settings.hidden) return;
    const hadFocus = settings.contains(document.activeElement);
    trigger.setAttribute("aria-expanded", "false");
    springTo(settings, {
      opacity: 0,
      y: -6,
      scale: 0.94,
      response: 0.22,
      damping: 1,
      onDone: () => {
        settings.hidden = true;
      },
    });
    if (hadFocus) trigger.focus();
  }
}
async function syncKeysSummary() {
  const n = (await connectedCount()) + (ui.localModel ? 1 : 0);
  $("#set-keys-text").textContent =
    n === 0 ? "None connected" : `${n} connected`;
  $(".set-keys").classList.toggle("on", n > 0);
}
$("#set-keys-btn").addEventListener("click", () => {
  toggleSettings(false);
  void openKeys("manage");
});
$("#btn-settings").addEventListener("click", (e) => {
  e.stopPropagation();
  toggleSettings();
});
document.addEventListener("pointerdown", (e) => {
  if (
    !settings.hidden &&
    !settings.contains(e.target as Node) &&
    !(e.target as HTMLElement).closest("#btn-settings")
  )
    toggleSettings(false);
});
$<HTMLInputElement>("#set-name").addEventListener(
  "change",
  (e) => void savePrefs({ name: (e.target as HTMLInputElement).value.trim() }),
);
$<HTMLTextAreaElement>("#set-persona").addEventListener(
  "change",
  (e) =>
    void savePrefs({ persona: (e.target as HTMLTextAreaElement).value.trim() }),
);
$("#set-voice").addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>(
    "button[data-voice]",
  );
  if (!b) return;
  const voice = b.dataset.voice as VoiceName;
  setSegmented($("#set-voice"), voice);
  void savePrefs({ voice }).then(() =>
    backend.invoke("preview_voice", { voice }),
  );
});
$<HTMLInputElement>("#set-wake").addEventListener(
  "change",
  (e) => void savePrefs({ wake_word: (e.target as HTMLInputElement).checked }),
);
$<HTMLInputElement>("#set-spoken").addEventListener(
  "change",
  (e) => void savePrefs({ spoken: (e.target as HTMLInputElement).checked }),
);
$<HTMLInputElement>("#set-follow").addEventListener(
  "change",
  (e) => void savePrefs({ follow_up: (e.target as HTMLInputElement).checked }),
);
$<HTMLInputElement>("#set-duck").addEventListener(
  "change",
  (e) => void savePrefs({ duck_audio: (e.target as HTMLInputElement).checked }),
);
$<HTMLInputElement>("#set-autopilot").addEventListener(
  "change",
  (e) => void savePrefs({ autopilot: (e.target as HTMLInputElement).checked }),
);
$<HTMLInputElement>("#set-learning").addEventListener(
  "change",
  (e) => void savePrefs({ learning: (e.target as HTMLInputElement).checked }),
);
interface MemoryView {
  user: string[];
  memory: string[];
  shared_user: string[];
  shared_memory: string[];
}
async function refreshMemory() {
  const list = $("#set-memory-list");
  try {
    const view = await backend.invoke<MemoryView>("get_memory");
    list.replaceChildren();
    const addGroup = (
      title: string,
      target: "user" | "memory",
      entries: string[],
      shared = false,
    ) => {
      for (const entry of entries) {
        const row = document.createElement("div");
        row.className = "memory-entry";
        const body = document.createElement("span");
        const label = document.createElement("small");
        label.textContent = title;
        body.append(label, document.createTextNode(entry));
        row.append(body);
        if (!shared) {
          const remove = document.createElement("button");
          remove.type = "button";
          remove.className = "text-btn";
          remove.textContent = "Remove";
          remove.addEventListener("click", async () => {
            const result = await backend.invoke<{
              ok: boolean;
              error?: string;
            }>("update_memory", {
              target,
              action: "remove",
              text: "",
              oldText: entry,
            });
            if (!result.ok)
              toast(result.error ?? "Couldn't remove that memory.");
            else void refreshMemory();
          });
          row.append(remove);
        }
        list.append(row);
      }
    };
    addGroup("About you", "user", view.user);
    addGroup("Projects and notes", "memory", view.memory);
    addGroup("Shared from Hermes · read only", "user", view.shared_user, true);
    addGroup(
      "Shared from Hermes · read only",
      "memory",
      view.shared_memory,
      true,
    );
    if (!list.childElementCount) list.textContent = "Nothing saved yet.";
  } catch (e) {
    list.textContent = `Couldn't load memory: ${String(e)}`;
  }
}
$("#set-memory-refresh").addEventListener("click", () => void refreshMemory());
$("#set-memory-add").addEventListener("submit", async (event) => {
  event.preventDefault();
  const input = $<HTMLInputElement>("#set-memory-text");
  const text = input.value.trim();
  if (!text) return;
  const target = $<HTMLSelectElement>("#set-memory-target").value;
  const result = await backend.invoke<{ ok: boolean; error?: string }>(
    "update_memory",
    {
      target,
      action: "add",
      text,
      oldText: "",
    },
  );
  if (!result.ok) toast(result.error ?? "Couldn't save that memory.");
  else {
    input.value = "";
    void refreshMemory();
  }
});
$<HTMLInputElement>("#set-proactive").addEventListener(
  "change",
  (e) => void savePrefs({ proactive: (e.target as HTMLInputElement).checked }),
);
$<HTMLInputElement>("#set-login").addEventListener(
  "change",
  (e) =>
    void savePrefs({ start_at_login: (e.target as HTMLInputElement).checked }),
);
interface MicDevice {
  id: string;
  name: string;
}
/** Fills the microphone list; a saved mic that's unplugged stays listed as missing. */
async function syncMics() {
  const sel = $<HTMLSelectElement>("#set-mic");
  let mics: MicDevice[] = [];
  try {
    mics = await backend.invoke<MicDevice[]>("list_mics");
  } catch (e) {
    console.error(e);
  }
  const want = prefs?.mic ?? "";
  sel.replaceChildren(new Option("System default", ""));
  for (const m of mics) sel.append(new Option(m.name, m.id));
  if (want && !mics.some((m) => m.id === want || m.name === want))
    sel.append(new Option(`${want} (not connected)`, want));
  sel.value = want;
  customSelects.get("set-mic")?.refresh();
}
$<HTMLSelectElement>("#set-mic").addEventListener(
  "change",
  (e) => void savePrefs({ mic: (e.target as HTMLSelectElement).value }),
);
$<HTMLSelectElement>("#set-lang").addEventListener(
  "change",
  (e) => void savePrefs({ language: (e.target as HTMLSelectElement).value }),
);
$<HTMLInputElement>("#set-vocab").addEventListener(
  "change",
  (e) => void savePrefs({ vocabulary: (e.target as HTMLInputElement).value }),
);
$("#set-panels").addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>(
    "button[data-panels]",
  );
  if (!b) return;
  void savePrefs({ panels: b.dataset.panels as PanelMode });
});
$("#set-theme").addEventListener("change", (e) => {
  void savePrefs({ theme: (e.target as HTMLSelectElement).value as ThemePref });
});
$<HTMLInputElement>("#set-auto-update").addEventListener(
  "change",
  (e) =>
    void savePrefs({ auto_update: (e.target as HTMLInputElement).checked }),
);
$("#set-update-btn").addEventListener("click", async () => {
  const btn = $<HTMLButtonElement>("#set-update-btn");
  btn.disabled = true;
  btn.textContent = "Checking…";
  try {
    const msg = await backend.invoke<string>("check_for_updates");
    toast(msg);
  } catch (err) {
    toast(`Update check failed: ${String(err)}`);
  } finally {
    btn.disabled = false;
    btn.textContent = "Check now";
  }
});
$<HTMLInputElement>("#set-uncensored").addEventListener(
  "change",
  (e) => void savePrefs({ uncensored: (e.target as HTMLInputElement).checked }),
);
$("#set-wake-sens").addEventListener("click", (e) => {
  const b = (e.target as HTMLElement).closest<HTMLButtonElement>(
    "button[data-sens]",
  );
  if (!b) return;
  void savePrefs({ wake_sensitivity: b.dataset.sens as WakeSensitivity });
});
$("#set-guide-btn").addEventListener("click", () => {
  toggleSettings(false);
  void openOnboarding("welcome");
});

$("#set-diag-btn").addEventListener("click", async () => {
  const btn = $<HTMLButtonElement>("#set-diag-btn");
  btn.disabled = true;
  btn.textContent = "Saving…";
  try {
    const path = await backend.invoke<string>("save_diagnostics");
    toast(
      `Saved ${path.split(/[\\/]/).pop()} to Downloads. Keys and personal details are removed; attach it to your GitHub issue.`,
    );
  } catch (e) {
    toast(`Couldn't save diagnostics: ${e}`);
  } finally {
    btn.disabled = false;
    btn.textContent = "Save diagnostics";
  }
});
$("#set-report-btn").addEventListener("click", async () => {
  const btn = $<HTMLButtonElement>("#set-report-btn");
  btn.disabled = true;
  try {
    const path = await backend.invoke<string>("report_problem");
    toast(
      `Opened a new issue on GitHub. Attach ${path.split(/[\\/]/).pop()} from Downloads; keys and personal details are already removed.`,
    );
  } catch (e) {
    toast(`Couldn't start the report: ${e}`);
  } finally {
    btn.disabled = false;
  }
});
$("#set-admin-btn").addEventListener("click", () => {
  toggleSettings(false);
  adminBtn.click();
});

$("#btn-clear").addEventListener("click", async () => {
  await backend.invoke("reset_conversation");
  feed.replaceChildren();
  setHeard("");
  replyEl.textContent = "";
  toast("New session started. Conversation cleared; saved memory is kept.");
});

// ------------------------------------------------------------------ confirmations

interface ConfirmReq {
  id: number;
  title: string;
  detail: string;
  irreversible?: boolean;
  /** Set for a question from Darling (`ask_user`): its choices, best first. */
  choices?: string[];
}
const confirmQueue: ConfirmReq[] = [];
const sheet = $("#confirm");
const scrim = $("#scrim");
let activeConfirm: ConfirmReq | null = null;
let confirmReturnFocus: HTMLElement | null = null;
const closingConfirms = new Set<number>();
const CONFIRM_SECONDS = 90;
const QUESTION_SECONDS = 120;
const questionInput = $<HTMLInputElement>("#question-input");

/** The question's choices as buttons: 1–4 pick one, the first is the recommended one. */
function renderChoices(choices: string[]) {
  const box = $("#question-choices");
  box.replaceChildren(
    ...choices.map((text, i) => {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "choice";
      const key = document.createElement("kbd");
      key.textContent = String(i + 1);
      const label = document.createElement("span");
      label.textContent = text;
      b.append(key, label);
      if (i === 0 && choices.length > 1) {
        const tag = document.createElement("span");
        tag.className = "tag";
        tag.textContent = "Recommended";
        b.append(tag);
      }
      b.addEventListener("click", () => dismissConfirm(true, {}, text));
      return b;
    }),
  );
}

function presentConfirm(req: ConfirmReq, keepScrim: boolean) {
  if (!activeConfirm)
    confirmReturnFocus = document.activeElement as HTMLElement;
  activeConfirm = req;
  const asking = req.choices !== undefined;
  ui.confirming = true;
  ui.asking = asking;
  $("#confirm-title").textContent = req.title;
  $("#confirm-detail").textContent = req.detail;
  const risk = $("#confirm-risk");
  risk.textContent = req.irreversible
    ? "This change may be difficult or impossible to undo."
    : "No irreversible risk was flagged for this request.";
  risk.classList.toggle("is-warning", !!req.irreversible);
  risk.hidden = asking;
  const details = $<HTMLDetailsElement>("#approval-details");
  details.open = false;
  details.hidden = asking || !req.detail.trim();
  $("#confirm-note").hidden = asking;
  sheet.classList.toggle("question", asking);
  $("#question-ui").hidden = !asking;
  $("#confirm-actions").hidden = asking;
  $("#question-actions").hidden = !asking;
  renderChoices(req.choices ?? []);
  questionInput.value = "";
  sheet.hidden = false;
  sheet.style.marginTop = `${-sheet.offsetHeight / 2}px`;
  if (!keepScrim) {
    scrim.hidden = false;
    place(scrim, { opacity: 0 });
    springTo(scrim, { opacity: 1, response: 0.3 });
  }
  place(sheet, { opacity: 0, y: 36, scale: 0.97 }, true);
  springTo(sheet, {
    opacity: 1,
    y: 0,
    scale: 1,
    centered: true,
    response: 0.38,
    damping: 0.92,
  });
  const bar = $("#confirm-timer");
  bar.style.transition = "none";
  bar.style.transform = "scaleX(1)";
  void bar.offsetWidth;
  bar.style.transition = `transform ${asking ? QUESTION_SECONDS : CONFIRM_SECONDS}s linear`;
  bar.style.transform = "scaleX(0)";
  if (asking)
    (
      document.querySelector<HTMLElement>("#question-choices .choice") ??
      questionInput
    ).focus();
  else $<HTMLButtonElement>("#confirm-deny").focus(); // the safe choice has focus
  refreshState();
}

/** approved=null: the backend already resolved it (timed out) — don't answer twice.
 *  For a question, approved=true sends `text` and false skips it. */
function dismissConfirm(
  approved: boolean | null,
  opts: { velocityY?: number; fromY?: number } = {},
  text?: string,
) {
  const req = activeConfirm;
  if (!req || closingConfirms.has(req.id)) return;
  closingConfirms.add(req.id);
  if (approved !== null && req.choices !== undefined)
    void backend.invoke("answer_question", {
      id: req.id,
      answer: approved && text?.trim() ? text.trim() : null,
    });
  else if (approved !== null)
    void backend.invoke("confirm_reply", { id: req.id, approved });
  springTo(sheet, {
    opacity: 0,
    y: (opts.fromY ?? 0) + 72,
    scale: 0.97,
    centered: true,
    response: 0.34,
    damping: 0.9,
    velocityY: opts.velocityY,
    fromY: opts.fromY,
    onDone: () => {
      closingConfirms.delete(req.id);
      const next = confirmQueue.shift() ?? null;
      if (next) {
        presentConfirm(next, true);
        return;
      }
      activeConfirm = null;
      ui.confirming = ui.asking = false;
      sheet.hidden = true;
      const returnFocus = confirmReturnFocus;
      confirmReturnFocus = null;
      if (returnFocus?.isConnected) returnFocus.focus();
      springTo(scrim, {
        opacity: 0,
        response: 0.28,
        onDone: () => {
          scrim.hidden = true;
        },
      });
      refreshState();
    },
  });
}

function answer(approved: boolean) {
  dismissConfirm(approved);
}

backend.listen<ConfirmReq>("confirm", (req) => {
  confirmQueue.push(req);
  if (!activeConfirm) presentConfirm(confirmQueue.shift()!, false);
});
$("#approval-details").addEventListener("toggle", () => {
  if (!sheet.hidden) sheet.style.marginTop = `${-sheet.offsetHeight / 2}px`;
});
backend.listen<{ id: number; question: string; choices: string[] }>(
  "question",
  (q) => {
    confirmQueue.push({
      id: q.id,
      title: q.question,
      detail: "",
      choices: q.choices,
    });
    if (!activeConfirm) presentConfirm(confirmQueue.shift()!, false);
  },
);
backend.listen<number>("confirm_closed", (id) => {
  const i = confirmQueue.findIndex((c) => c.id === id);
  if (i >= 0) confirmQueue.splice(i, 1);
  if (activeConfirm?.id === id && !closingConfirms.has(id))
    dismissConfirm(null);
});
$("#confirm-ok").addEventListener("click", () => answer(true));
$("#confirm-deny").addEventListener("click", () => answer(false));
$("#question-skip").addEventListener("click", () => answer(false));
$<HTMLFormElement>("#question-form").addEventListener("submit", (e) => {
  e.preventDefault();
  if (questionInput.value.trim()) dismissConfirm(true, {}, questionInput.value);
});
document.addEventListener("keydown", (e) => {
  if (!activeConfirm) return;
  const asking = activeConfirm.choices !== undefined;
  if (e.key === "Tab") {
    const focusable = Array.from(
      sheet.querySelectorAll<HTMLElement>(
        "button:not(:disabled), input:not(:disabled), summary",
      ),
    ).filter((el) => !el.closest("[hidden]") && el.offsetParent !== null);
    const first = focusable[0];
    const last = focusable.at(-1);
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last?.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first?.focus();
    }
  } else if (e.key === "Escape") {
    e.preventDefault();
    answer(false);
  } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && !asking) {
    e.preventDefault();
    answer(true);
  } else if (
    asking &&
    document.activeElement !== questionInput &&
    /^[1-4]$/.test(e.key) &&
    !e.ctrlKey &&
    !e.metaKey &&
    !e.altKey
  ) {
    const pick = activeConfirm.choices?.[Number(e.key) - 1];
    if (pick !== undefined) {
      e.preventDefault();
      dismissConfirm(true, {}, pick);
    }
  }
});

// ------------------------------------------------------------------ timers

let timerSeq = 0;
const timers = new Map<
  string,
  { label: string; end: number; el: HTMLLIElement }
>();
backend.listen<{ label: string; seconds: number; state: "set" | "fired" }>(
  "timer",
  (t) => {
    const box = $("#timers");
    const list = $("#timer-list");
    if (t.state === "set") {
      const el = document.createElement("li");
      el.innerHTML = '<span></span><span class="mono"></span>';
      el.firstElementChild!.textContent = t.label;
      list.append(el);
      timers.set(`timer-${++timerSeq}`, {
        label: t.label,
        end: Date.now() + t.seconds * 1000,
        el,
      });
      box.hidden = false;
    } else {
      toast(`Timer: ${t.label}`);
    }
  },
);
setInterval(() => {
  for (const [k, t] of timers) {
    const left = Math.max(0, Math.round((t.end - Date.now()) / 1000));
    const out = t.el.lastElementChild!;
    out.textContent =
      left >= 3600
        ? `${Math.floor(left / 3600)}:${String(Math.floor((left % 3600) / 60)).padStart(2, "0")}:${String(left % 60).padStart(2, "0")}`
        : `${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`;
    if (left === 0) {
      t.el.classList.add("done");
      setTimeout(() => {
        t.el.remove();
        timers.delete(k);
        if (!timers.size) $("#timers").hidden = true;
      }, 8000);
      timers.set(k, { ...t, end: Infinity });
    }
  }
}, 1000);

// ------------------------------------------------------------------ boot

/** The screens a launch opens, in order: the welcome on first run (which can find and
 *  import keys, then restarts), the AI Providers sheet while Darling has no brain, and
 *  the admin unlock on later launches (the sudo password is never stored). */
async function firstScreens(p: Prefs) {
  if (!p.onboarded) await openOnboarding("welcome");
  if (ui.noBrain) {
    finishReply(
      "I need an AI provider to think: a free key, or a model on this computer. Open Settings > AI Providers.",
      true,
    );
    await openKeys("setup");
  }
  if (p.onboarded && !p.admin && !onWindows) void openOnboarding("unlock");
  const next = localStorage.getItem(NEXT_INPUT);
  if (next !== null) {
    localStorage.removeItem(NEXT_INPUT);
    input.value = next;
  }
}

function applyDesignPreview(p: Prefs, scenario: string | null): Prefs {
  if (location.hostname !== "127.0.0.1" && location.hostname !== "localhost")
    return p;
  if (!scenario) return p;
  const previewPrefs = { ...p, onboarded: true, admin: true };
  const appearance = new URLSearchParams(location.search).get("appearance");
  if (appearance === "light" || appearance === "dark")
    document.documentElement.dataset.appearance = appearance;
  if (scenario === "listening") ui.listening = true;
  if (scenario === "working") ui.busy = true;
  if (scenario === "speaking") ui.speaking = true;
  if (scenario === "offline") ui.online = false;
  if (scenario === "approval") {
    window.setTimeout(() => {
      presentConfirm(
        {
          id: 9001,
          title: "Move 14 files to Trash?",
          detail:
            "From: ~/Downloads/old-reports\n\n14 files · 18.4 MB\nRecoverable from Trash until it is emptied.",
        },
        false,
      );
    }, 180);
  }
  return previewPrefs;
}

// ------------------------------------------------------------------ background agents strip

interface AgentJobView {
  id: string;
  task: string;
  kind: string;
  mode: string;
  state: "running" | "done" | "failed" | "stopped";
  phase?: string | null;
  last_action?: string | null;
  steps_run: number;
  elapsed_secs: number;
}

const agentsBox = $("#agents-box");
const agentList = $("#agent-list");

function renderAgents(jobs: AgentJobView[]) {
  const active = jobs.filter((j) => j.state === "running");
  agentsBox.hidden = active.length === 0;
  agentList.replaceChildren(
    ...active.map((j) => {
      const li = document.createElement("li");
      li.className = "agent-row";
      const icon = svgIcon(j.mode === "dispatch" ? "layers" : "bot");
      const title = document.createElement("span");
      title.className = "agent-title";
      title.textContent = j.task;
      const stopBtn = document.createElement("button");
      stopBtn.type = "button";
      stopBtn.className = "icon-btn agent-stop";
      stopBtn.title = `Stop agent ${j.id}`;
      stopBtn.setAttribute("aria-label", `Stop agent ${j.id}`);
      stopBtn.append(svgIcon("stop"));
      stopBtn.addEventListener("click", () => {
        void backend.invoke("stop_agent", { id: j.id }).catch(() => {});
      });
      const meta = document.createElement("span");
      meta.className = "agent-meta";
      const mins = Math.floor(j.elapsed_secs / 60);
      const secs = j.elapsed_secs % 60;
      const elapsed = mins > 0 ? `${mins}m ${secs}s` : `${secs}s`;
      const parts = [
        j.id,
        j.phase ?? "running",
        j.steps_run ? `${j.steps_run} step${j.steps_run === 1 ? "" : "s"}` : "",
        elapsed,
      ].filter(Boolean);
      meta.textContent = j.last_action
        ? `${parts.join(" · ")} — ${j.last_action}`
        : parts.join(" · ");
      li.append(icon, title, stopBtn, meta);
      return li;
    }),
  );
}

backend.listen<AgentJobView[]>("agents_updated", renderAgents);

installCustomSelects();

(async () => {
  try {
    const p = await backend.invoke<Prefs>("get_prefs");
    const scenario = new URLSearchParams(location.search).get(
      "darling-preview",
    );
    applyPrefs(applyDesignPreview(p, scenario));
    requestAnimationFrame(() => {
      requestAnimationFrame(() => void backend.invoke("ui_ready"));
    });
    // Not awaited: telemetry and the reactor run while the user is in these screens.
    if (!scenario) firstScreens(p).catch((e) => toast(String(e), true));
    if (scenario) refreshState();
  } catch (e) {
    toast(`Backend unavailable: ${e}`, true);
  }
  backend
    .invoke<AgentJobView[]>("list_agents")
    .then(renderAgents)
    .catch(() => {});
  refreshState();
  void pollStats();
  if (onboard.hidden && !keysOpen()) input.focus();
})();

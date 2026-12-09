// AI keys: the first thing a new install sees when no brain is connected, and the key manager
// behind Settings. Keys are verified with the provider where that's free, saved to the user's
// own key file by the backend, and only ever come back masked ("…x9Qa").

import { backend } from "./backend";
import { place, springTo } from "./springs";

type Tier = "essential" | "recommended" | "optional";
export interface KeyStatus {
  env: string;
  name: string;
  purpose: string;
  url: string;
  tier: Tier;
  prefix: string | null;
  set: boolean;
  hint: string | null;
}

const TIER_LABEL: Record<Tier, string> = {
  essential: "Start here",
  recommended: "Recommended",
  optional: "Optional",
};
const TIER_ORDER: Tier[] = ["essential", "recommended", "optional"];

const $ = <T extends HTMLElement = HTMLElement>(
  sel: string,
  root: ParentNode = document,
) => {
  const el = root.querySelector<T>(sel);
  if (!el) throw new Error(`missing ${sel}`);
  return el;
};

const scrim = $("#keys");
const card = $(".keys", scrim);
const list = $("#key-list");
const restartBtn = $<HTMLButtonElement>("#keys-restart");
const laterBtn = $<HTMLButtonElement>("#keys-later");

let keys: KeyStatus[] = [];
/** Keys saved or removed this session: they take effect after a restart. */
const pending = new Map<string, "saved" | "removed">();
let resolveClose: (() => void) | null = null;
let lastFocus: HTMLElement | null = null;

export const keysOpen = () => !scrim.hidden;

/** Number of keys Darling loaded at startup (for the Settings summary). */
export async function connectedCount(): Promise<number> {
  try {
    keys = await backend.invoke<KeyStatus[]>("keys_status");
  } catch {
    return 0;
  }
  return keys.filter((k) => k.set).length;
}

/** Opens the key sheet. `setup` is the first-run framing; resolves when it closes. */
export async function openKeys(mode: "setup" | "manage"): Promise<void> {
  try {
    keys = await backend.invoke<KeyStatus[]>("keys_status");
  } catch (e) {
    keys = [];
    console.error(e);
  }
  $("#keys-title").textContent =
    mode === "setup" ? "Connect your AI" : "AI keys";
  $("#keys-sub").textContent =
    mode === "setup"
      ? "Darling thinks with your own free keys. Groq alone gets me talking — each extra key makes me sharper and harder to rate-limit."
      : "Add, replace or remove the keys Darling uses. Each one is free to get.";
  laterBtn.textContent = mode === "setup" ? "Later" : "Done";
  render();
  lastFocus = document.activeElement as HTMLElement | null;
  scrim.hidden = false;
  place(scrim, { opacity: 0 });
  springTo(scrim, { opacity: 1, response: 0.3 });
  place(card, { opacity: 0, y: 14, scale: 0.97 });
  springTo(card, { opacity: 1, y: 0, scale: 1, response: 0.42, damping: 0.9 });
  list.querySelector<HTMLButtonElement>(".key-add, .key-get")?.focus();
  return new Promise((r) => (resolveClose = r));
}

function closeKeys() {
  if (scrim.hidden) return;
  springTo(card, {
    opacity: 0,
    y: 10,
    scale: 0.97,
    response: 0.3,
    onDone: () => {
      scrim.hidden = true;
    },
  });
  springTo(scrim, { opacity: 0, response: 0.3 });
  lastFocus?.focus();
  resolveClose?.();
  resolveClose = null;
}

function el<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  cls?: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function render() {
  list.replaceChildren();
  for (const tier of TIER_ORDER) {
    const group = keys.filter((k) => k.tier === tier);
    if (!group.length) continue;
    const head = el("li", "key-group", TIER_LABEL[tier]);
    head.setAttribute("aria-hidden", "true");
    list.append(head);
    for (const k of group) list.append(row(k));
  }
  syncRestart();
}

function statusText(k: KeyStatus): { text: string; on: boolean } {
  const p = pending.get(k.env);
  if (p === "saved") return { text: "Saved · restart to use", on: true };
  if (p === "removed") return { text: "Removed · restart to apply", on: false };
  if (k.set) return { text: `Connected ${k.hint ?? ""}`.trim(), on: true };
  return { text: "Not connected", on: false };
}

function row(k: KeyStatus): HTMLLIElement {
  const li = el("li", "key-row");
  li.dataset.env = k.env;

  const info = el("div", "key-info");
  const name = el("div", "key-name", k.name);
  const st = statusText(k);
  const status = el("span", "key-status", st.text);
  status.dataset.on = String(st.on);
  name.append(status);
  info.append(name, el("p", "key-purpose", k.purpose));

  const side = el("div", "key-side");
  const live = k.set || pending.get(k.env) === "saved";
  if (live && pending.get(k.env) !== "removed") {
    const replace = el("button", "text-btn key-add", "Replace");
    const remove = el("button", "text-btn key-remove", "Remove");
    replace.type = remove.type = "button";
    remove.setAttribute("aria-label", `Remove ${k.name} key`);
    side.append(replace, remove);
  } else {
    const get = el("button", "text-btn key-get", "Get free key ↗");
    get.type = "button";
    get.setAttribute(
      "aria-label",
      `Get a free ${k.name} key (opens your browser)`,
    );
    const add = el("button", "btn key-add", "Add");
    add.type = "button";
    side.append(get, add);
  }

  const form = el("form", "key-form");
  form.hidden = true;
  form.autocomplete = "off";
  const input = el("input");
  input.type = "password";
  input.spellcheck = false;
  input.autocomplete = "off";
  input.placeholder = k.prefix
    ? `Paste your ${k.name} key (${k.prefix}…)`
    : `Paste your ${k.name} key`;
  input.setAttribute("aria-label", `${k.name} API key`);
  const save = el("button", "btn accent", "Save");
  save.type = "submit";
  const msg = el("p", "key-msg");
  msg.setAttribute("role", "status");
  form.append(input, save, msg);

  li.append(info, side, form);
  return li;
}

function syncRestart() {
  restartBtn.disabled = pending.size === 0;
  restartBtn.hidden = pending.size === 0;
}

function showForm(li: HTMLElement) {
  const form = $<HTMLFormElement>(".key-form", li);
  if (!form.hidden) return;
  form.hidden = false;
  place(form, { opacity: 0, y: -4 });
  springTo(form, { opacity: 1, y: 0, response: 0.3 });
  $<HTMLInputElement>("input", form).focus();
}

list.addEventListener("click", async (e) => {
  const t = e.target as HTMLElement;
  const li = t.closest<HTMLElement>(".key-row");
  if (!li) return;
  const env = li.dataset.env!;
  if (t.closest(".key-get")) {
    try {
      await backend.invoke("open_key_page", { env });
    } catch (err) {
      const k = keys.find((x) => x.env === env);
      if (k) window.open(k.url, "_blank", "noopener");
      else console.error(err);
    }
    showForm(li);
  } else if (t.closest(".key-add")) {
    showForm(li);
  } else if (t.closest(".key-remove")) {
    const btn = t.closest<HTMLButtonElement>(".key-remove")!;
    btn.disabled = true;
    try {
      await backend.invoke("remove_key", { env });
      pending.set(env, "removed");
      li.replaceWith(row(keys.find((k) => k.env === env)!));
      syncRestart();
    } catch (err) {
      btn.disabled = false;
      $(".key-msg", li).textContent = String(err);
      showForm(li);
    }
  }
});

list.addEventListener("submit", async (e) => {
  e.preventDefault();
  const form = e.target as HTMLFormElement;
  const li = form.closest<HTMLElement>(".key-row")!;
  const env = li.dataset.env!;
  const input = $<HTMLInputElement>("input", form);
  const save = $<HTMLButtonElement>("button", form);
  const msg = $(".key-msg", form);
  const value = input.value.trim();
  if (!value) {
    input.focus();
    return;
  }
  save.disabled = true;
  save.textContent = "Checking…";
  msg.textContent = "";
  msg.dataset.tone = "";
  try {
    const verified = await backend.invoke<boolean>("save_key", { env, value });
    input.value = "";
    pending.set(env, "saved");
    const k = keys.find((x) => x.env === env)!;
    const fresh = row(k);
    li.replaceWith(fresh);
    const note = $(".key-msg", fresh);
    $<HTMLFormElement>(".key-form", fresh).hidden = false;
    $(".key-form input", fresh).hidden = true;
    $(".key-form button", fresh).hidden = true;
    note.dataset.tone = "ok";
    note.textContent = verified
      ? `${k.name} confirmed this key. Restart Darling to start using it.`
      : `Saved. ${k.name} has no free check, so it's tested on first use.`;
    syncRestart();
    restartBtn.focus();
  } catch (err) {
    msg.dataset.tone = "error";
    msg.textContent = String(err);
    input.select();
  } finally {
    save.disabled = false;
    save.textContent = "Save";
  }
});

laterBtn.addEventListener("click", closeKeys);
restartBtn.addEventListener("click", async () => {
  restartBtn.disabled = true;
  restartBtn.textContent = "Restarting…";
  try {
    await backend.invoke("restart_app");
  } catch {
    restartBtn.disabled = false;
    restartBtn.textContent = "Restart to apply";
  }
});
scrim.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    e.stopPropagation();
    closeKeys();
  }
});
scrim.addEventListener("pointerdown", (e) => {
  if (e.target === scrim) closeKeys();
});

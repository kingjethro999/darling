// AI Providers and AI Tools: the first thing a new install sees when no brain is connected,
// and the manager behind Settings. Providers are the brains Darling thinks with; tools are
// the search and page-reading services it calls. Keys are verified with the provider where
// that's free, saved to the user's own key file by the backend, and only ever come back
// masked ("…x9Qa"). A local model (Ollama, LM Studio, llama.cpp, any OpenAI-compatible
// server) lets Darling think with no internet.

import { backend } from "./backend";
import {
  foundList,
  importKeys,
  listNames,
  seekKeys,
  summary,
  ticked,
  type FoundKey,
} from "./seek";
import { place, springTo } from "./springs";

type Tier = "uncensored" | "recommended" | "optional";
export interface KeyStatus {
  env: string;
  name: string;
  purpose: string;
  url: string;
  kind: "provider" | "tool";
  tier: Tier;
  prefixes: string[];
  set: boolean;
  hint: string | null;
}

const TIER_LABEL: Record<Tier, string> = {
  uncensored: "Uncensored · used while Uncensored mode is on",
  recommended: "Recommended · free",
  optional: "Optional · paid",
};
const TIER_ORDER: Tier[] = ["uncensored", "recommended", "optional"];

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
/** The local model Darling started with, if any. */
let localModel: string | null = null;
interface LocalServer {
  name: string;
  base: string;
  models: string[];
}
/** Keys saved or removed this session: they take effect after a restart. */
const pending = new Map<string, "saved" | "removed">();
let resolveClose: (() => void) | null = null;
let lastFocus: HTMLElement | null = null;
/** First run (`setup`) or Settings (`manage`). */
let sheetMode: "setup" | "manage" = "manage";
/** The last look for keys on this computer, until its keys are imported or it's redone. */
let seekFound: FoundKey[] | null = null;
/** What the last import did, shown in the find-keys row. */
let seekNote = "";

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
    localModel =
      (await backend.invoke<{ local_model: string | null }>("get_prefs"))
        .local_model ?? null;
  } catch (e) {
    keys = [];
    console.error(e);
  }
  $("#keys-title").textContent =
    mode === "setup" ? "Connect your AI" : "AI Providers";
  $("#keys-sub").textContent =
    mode === "setup"
      ? "Darling thinks with your own keys or a model on this computer. Groq gets me thinking and hearing fast — add OpenRouter for Fish Audio voices, and NVIDIA or Gemini for the deep team."
      : "Add, replace or remove the AI providers Darling uses, in the cloud or on this computer.";
  laterBtn.textContent = mode === "setup" ? "Later" : "Done";
  sheetMode = mode;
  seekFound = null;
  seekNote = "";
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

function groupHead(text: string, section = false): HTMLLIElement {
  const head = el("li", section ? "key-section" : "key-group", text);
  head.setAttribute("aria-hidden", "true");
  return head;
}

function render() {
  list.replaceChildren(seekRow(), groupHead("AI providers", true));
  const providers = keys.filter((k) => k.kind === "provider");
  for (const tier of TIER_ORDER) {
    const group = providers.filter((k) => k.tier === tier);
    if (!group.length) continue;
    list.append(groupHead(TIER_LABEL[tier]));
    for (const k of group) list.append(row(k));
  }
  list.append(groupHead("On this computer · works offline"), localRow());
  const tools = keys.filter((k) => k.kind === "tool");
  if (tools.length) {
    list.append(
      groupHead("AI tools", true),
      groupHead("Search and page reading · Darling uses whichever you add"),
    );
    for (const k of tools) list.append(row(k));
  }
  syncRestart();
}

/** The find-keys row: look through this computer's settings files for keys the user
 *  already has, then tick the ones to import. */
function seekRow(): HTMLLIElement {
  const li = el("li", "key-row seek-row");
  li.dataset.env = "SEEK";
  const info = el("div", "key-info");
  info.append(
    el("div", "key-name", "Find keys on this computer"),
    el(
      "p",
      "key-purpose",
      "Darling looks through shell profiles, .env files and other AI apps' settings for keys you already have. The keys never reach an AI model; you see only their last four characters.",
    ),
  );
  const side = el("div", "key-side");
  const look = el(
    "button",
    seekFound ? "text-btn seek-look" : "btn seek-look",
    seekFound ? "Look again" : "Look",
  );
  look.type = "button";
  side.append(look);
  const body = el("div", "seek-body");
  const msg = el("p", "key-msg", seekNote);
  msg.setAttribute("role", "status");
  msg.dataset.tone = seekNote ? "ok" : "";
  body.append(msg);
  if (seekFound?.some((k) => !k.saved)) {
    const found = foundList(seekFound, () => syncSeekImport(li));
    const actions = el("div", "seek-actions");
    const imp = el("button", "btn accent seek-import", "Import");
    imp.type = "button";
    actions.append(imp);
    body.append(found, actions);
  }
  li.append(info, side, body);
  if (seekFound) syncSeekImport(li);
  return li;
}

function syncSeekImport(li: HTMLElement) {
  const found = li.querySelector<HTMLElement>(".found-list");
  const imp = li.querySelector<HTMLButtonElement>(".seek-import");
  if (!found || !imp || !seekFound) return;
  const n = ticked(found, seekFound).length;
  imp.disabled = n === 0;
  imp.textContent = n ? `Import ${n} key${n === 1 ? "" : "s"}` : "Import";
}

async function look(li: HTMLElement) {
  const btn = $<HTMLButtonElement>(".seek-look", li);
  const msg = $(".key-msg", li);
  btn.disabled = true;
  btn.textContent = "Looking…";
  msg.dataset.tone = "";
  msg.textContent =
    "Looking through your settings files, then asking each provider whether its key still works…";
  try {
    const r = await seekKeys();
    seekFound = r.keys;
    seekNote = summary(r);
  } catch (e) {
    btn.disabled = false;
    btn.textContent = seekFound ? "Look again" : "Look";
    msg.dataset.tone = "error";
    msg.textContent = `Couldn't look just now: ${e}`;
    return;
  }
  const fresh = seekRow();
  $(".key-msg", fresh).dataset.tone = "";
  li.replaceWith(fresh);
  const found = fresh.querySelector<HTMLElement>(".found-list");
  if (found) {
    place(found, { opacity: 0, y: -4 });
    springTo(found, { opacity: 1, y: 0, response: 0.3 });
  }
  seekNote = "";
}

async function importFound(li: HTMLElement) {
  const found = li.querySelector<HTMLElement>(".found-list");
  if (!found || !seekFound) return;
  const chosen = ticked(found, seekFound);
  const imp = $<HTMLButtonElement>(".seek-import", li);
  const msg = $(".key-msg", li);
  imp.disabled = true;
  imp.textContent = "Importing…";
  try {
    const names = await importKeys(chosen);
    for (const k of chosen) pending.set(k.env, "saved");
    seekFound = null;
    seekNote = `Imported ${listNames(names)}. Restart Darling to start using them.`;
    render();
    restartBtn.focus();
  } catch (e) {
    msg.dataset.tone = "error";
    msg.textContent = String(e);
    syncSeekImport(li);
  }
}

/** The local model row: find running servers, pick a model, or enter any server. */
function localRow(): HTMLLIElement {
  const li = el("li", "key-row local-row");
  li.dataset.env = "LOCAL";
  const info = el("div", "key-info");
  const name = el("div", "key-name", "Local model");
  const p = pending.get("LOCAL");
  const on = (localModel && p !== "removed") || p === "saved";
  const status = el(
    "span",
    "key-status",
    p === "saved"
      ? "Saved · restart to use"
      : p === "removed"
        ? "Removed · restart to apply"
        : localModel
          ? `Using ${localModel}`
          : "Not set up",
  );
  status.dataset.on = String(Boolean(on));
  name.append(status);
  info.append(
    name,
    el(
      "p",
      "key-purpose",
      "Ollama, LM Studio, llama.cpp or any OpenAI-compatible server. Darling thinks with it when the internet is down, or always if you prefer. Pick a model that can use tools (8B or larger works best).",
    ),
  );
  const side = el("div", "key-side");
  if (on) {
    const change = el("button", "text-btn local-find", "Change");
    const remove = el("button", "text-btn key-remove local-remove", "Remove");
    change.type = remove.type = "button";
    side.append(change, remove);
  } else {
    const find = el("button", "btn local-find", "Set up");
    find.type = "button";
    side.append(find);
  }

  const form = el("form", "key-form local-form");
  form.hidden = true;
  form.autocomplete = "off";
  const pick = el("select", "local-pick");
  pick.setAttribute("aria-label", "Local model");
  const base = el("input", "local-base");
  base.placeholder = "Server address, e.g. http://127.0.0.1:11434/v1";
  base.setAttribute("aria-label", "Server address");
  const model = el("input", "local-model");
  model.placeholder = "Model name, e.g. qwen3:8b";
  model.setAttribute("aria-label", "Model name");
  const key = el("input", "local-key");
  key.type = "password";
  key.placeholder = "Key, only if the server needs one";
  key.setAttribute("aria-label", "Server key");
  for (const i of [base, model, key]) {
    i.spellcheck = false;
    i.autocomplete = "off";
  }
  const prefer = el("label", "switch local-prefer");
  prefer.innerHTML =
    '<span>Prefer it over cloud models</span><input type="checkbox" /><i></i>';
  const save = el("button", "btn accent", "Save");
  save.type = "submit";
  const msg = el("p", "key-msg");
  msg.setAttribute("role", "status");
  form.append(pick, base, model, key, prefer, save, msg);
  li.append(info, side, form);
  return li;
}

/** Fills the picker with the models running servers report, plus "Another server". */
async function findLocal(li: HTMLElement) {
  const form = $<HTMLFormElement>(".local-form", li);
  const pick = $<HTMLSelectElement>(".local-pick", form);
  const msg = $(".key-msg", form);
  pick.replaceChildren(el("option", undefined, "Looking for local servers…"));
  pick.disabled = true;
  showForm(li);
  let servers: LocalServer[] = [];
  try {
    servers = await backend.invoke<LocalServer[]>("local_servers");
  } catch (e) {
    console.error(e);
  }
  pick.replaceChildren();
  for (const sv of servers) {
    for (const m of sv.models) {
      const o = el("option", undefined, `${sv.name} · ${m}`);
      o.value = JSON.stringify({ base: sv.base, model: m });
      pick.append(o);
    }
  }
  const other = el("option", undefined, "Another server…");
  other.value = "";
  pick.append(other);
  pick.disabled = false;
  msg.dataset.tone = "";
  msg.textContent = servers.length
    ? ""
    : "No Ollama, LM Studio or llama.cpp server is running. Start one, or enter its address below.";
  syncLocalFields(form);
}

function syncLocalFields(form: HTMLElement) {
  const custom = $<HTMLSelectElement>(".local-pick", form).value === "";
  $(".local-base", form).hidden = !custom;
  $(".local-model", form).hidden = !custom;
  $(".local-key", form).hidden = !custom;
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
    const free = k.tier === "recommended" || k.kind === "tool";
    const get = el(
      "button",
      "text-btn key-get",
      free ? "Get free key ↗" : "Get key ↗",
    );
    get.type = "button";
    get.setAttribute(
      "aria-label",
      `Get a ${free ? "free " : ""}${k.name} key (opens your browser)`,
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
  input.placeholder = k.prefixes.length
    ? `Paste your ${k.name} key (${k.prefixes[0]}…)`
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
  if (t.closest(".seek-look")) {
    void look(li);
    return;
  }
  if (t.closest(".seek-import")) {
    void importFound(li);
    return;
  }
  if (t.closest(".local-find")) {
    void findLocal(li);
    return;
  }
  if (t.closest(".local-remove")) {
    try {
      await backend.invoke("remove_local_model");
      pending.set("LOCAL", "removed");
      li.replaceWith(localRow());
      syncRestart();
    } catch (err) {
      console.error(err);
    }
    return;
  }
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

list.addEventListener("change", (e) => {
  const t = e.target as HTMLElement;
  if (t.matches(".local-pick")) syncLocalFields(t.closest("form")!);
});

async function saveLocal(form: HTMLFormElement) {
  const li = form.closest<HTMLElement>(".key-row")!;
  const pick = $<HTMLSelectElement>(".local-pick", form);
  const save = $<HTMLButtonElement>("button[type=submit]", form);
  const msg = $(".key-msg", form);
  const chosen = pick.value
    ? (JSON.parse(pick.value) as { base: string; model: string })
    : {
        base: $<HTMLInputElement>(".local-base", form).value.trim(),
        model: $<HTMLInputElement>(".local-model", form).value.trim(),
      };
  if (!chosen.base || !chosen.model) {
    msg.dataset.tone = "error";
    msg.textContent = "Enter the server address and the model name.";
    return;
  }
  save.disabled = true;
  save.textContent = "Checking…";
  try {
    const reached = await backend.invoke<boolean>("save_local_model", {
      local: {
        ...chosen,
        api_key: pick.value
          ? null
          : $<HTMLInputElement>(".local-key", form).value.trim() || null,
        prefer: $<HTMLInputElement>(".local-prefer input", form).checked,
      },
    });
    pending.set("LOCAL", "saved");
    const fresh = localRow();
    li.replaceWith(fresh);
    const note = $(".key-msg", fresh);
    const f = $<HTMLFormElement>(".local-form", fresh);
    f.hidden = false;
    for (const c of Array.from(f.children))
      if (c !== note) (c as HTMLElement).hidden = true;
    note.dataset.tone = "ok";
    note.textContent = reached
      ? `${chosen.model} is ready. Restart Darling to start using it.`
      : `Saved ${chosen.model}, but the server didn't answer just now. Start it before Darling needs it.`;
    syncRestart();
    restartBtn.focus();
  } catch (err) {
    msg.dataset.tone = "error";
    msg.textContent = String(err);
  } finally {
    save.disabled = false;
    save.textContent = "Save";
  }
}

list.addEventListener("submit", async (e) => {
  e.preventDefault();
  const form = e.target as HTMLFormElement;
  if (form.classList.contains("local-form")) {
    await saveLocal(form);
    return;
  }
  const li = form.closest<HTMLElement>(".key-row")!;
  const env = li.dataset.env!;
  const input = $<HTMLInputElement>("input", form);
  const save = $<HTMLButtonElement>("button[type=submit]", form);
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
/** A key is being entered: a form with a field showing, or found keys not yet imported.
 *  Coming back from the browser with a new key, a click beside the sheet mustn't lose it. */
const midEntry = () =>
  Boolean(
    list.querySelector(
      ".key-form:not([hidden]) :is(input, select):not([hidden]), .seek-body .found-list",
    ),
  );
// On first run and mid-entry only Later, Done or Esc close the sheet.
scrim.addEventListener("pointerdown", (e) => {
  if (e.target === scrim && sheetMode === "manage" && !midEntry()) closeKeys();
});

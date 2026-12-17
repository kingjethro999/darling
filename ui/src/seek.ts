// Key seeking: Darling looks through this computer's settings files (shell profiles, .env
// files, other AI apps' configs) for AI keys the user already has, and offers to set them
// up. The shell keeps the key values; the HUD only ever gets each key's name, where it was
// found, its last four characters and its length. Shared by the welcome and the key sheet.

import { backend } from "./backend";

export type FoundStatus = "active" | "rejected" | "unchecked" | "unreachable";
export interface FoundKey {
  id: number;
  env: string;
  name: string;
  /** The variable or setting it was found under. */
  var: string;
  /** Where it was found, `~`-relative, or "environment". */
  source: string;
  /** How many other places hold the same key. */
  also: number;
  /** The last four characters, e.g. "…x9Qa". */
  hint: string;
  len: number;
  /** Darling already uses this exact key. */
  saved: boolean;
  status: FoundStatus;
  /** Ticked by default: it works (or can't be checked) and is the newest of its kind. */
  pick: boolean;
}
export interface SeekResult {
  files: number;
  keys: FoundKey[];
}

export const seekKeys = () => backend.invoke<SeekResult>("seek_keys");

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

function verdict(k: FoundKey): { text: string; tone: "ok" | "off" | "bad" } {
  if (k.saved) return { text: "Already in Darling", tone: "off" };
  switch (k.status) {
    case "active":
      return { text: "Works", tone: "ok" };
    case "rejected":
      return { text: `Refused by ${k.name}`, tone: "bad" };
    case "unchecked":
      return { text: "Tested on first use", tone: "off" };
    case "unreachable":
      return { text: "Couldn't check just now", tone: "off" };
  }
}

/** The found keys as a checklist. Ticking a key unticks any other of the same kind, since
 *  Darling uses one key per provider. `onChange` runs after every tick. */
export function foundList(
  keys: FoundKey[],
  onChange: () => void,
): HTMLUListElement {
  const list = el("ul", "found-list");
  for (const k of keys) {
    const li = el("li", "found-row");
    const label = el("label", "found-label");
    const box = el("input");
    box.type = "checkbox";
    box.value = String(k.id);
    box.dataset.env = k.env;
    box.checked = k.pick;
    box.disabled = k.saved || k.status === "rejected";
    const name = el("span", "found-name", k.name);
    const tail = el("span", "found-tail", `${k.hint} · ${k.len} chars`);
    const v = verdict(k);
    const status = el("span", "found-status", v.text);
    status.dataset.tone = v.tone;
    const where = [k.source];
    if (k.var && k.var !== k.env) where.push(k.var);
    if (k.also)
      where.push(`also in ${k.also} other place${k.also === 1 ? "" : "s"}`);
    const from = el("span", "found-from", where.join(" · "));
    label.append(box, name, tail, status, from);
    li.append(label);
    list.append(li);
  }
  list.addEventListener("change", (e) => {
    const box = e.target as HTMLInputElement;
    if (box.checked)
      for (const other of list.querySelectorAll<HTMLInputElement>(
        "input[type=checkbox]",
      ))
        if (other !== box && other.dataset.env === box.dataset.env)
          other.checked = false;
    onChange();
  });
  return list;
}

/** The ticked keys in a list from `foundList`. */
export function ticked(list: HTMLElement, keys: FoundKey[]): FoundKey[] {
  const ids = new Set(
    Array.from(
      list.querySelectorAll<HTMLInputElement>("input[type=checkbox]:checked"),
      (b) => Number(b.value),
    ),
  );
  return keys.filter((k) => ids.has(k.id));
}

/** Saves the given found keys to Darling's key file. Resolves with the names imported. */
export const importKeys = (keys: FoundKey[]) =>
  backend.invoke<string[]>("import_keys", { ids: keys.map((k) => k.id) });

/** "Groq, NVIDIA and Tavily". */
export function listNames(names: string[]): string {
  if (names.length < 2) return names.join("");
  return `${names.slice(0, -1).join(", ")} and ${names[names.length - 1]}`;
}

/** What a finished look found, in one line. */
export function summary(r: SeekResult): string {
  const fresh = r.keys.filter((k) => !k.saved);
  const kinds = new Set(fresh.map((k) => k.env)).size;
  if (!fresh.length)
    return r.keys.length
      ? "Every key I found is one Darling already uses."
      : `I looked through ${r.files} settings files and found no AI keys.`;
  return `I found ${fresh.length} key${fresh.length === 1 ? "" : "s"} for ${kinds} service${kinds === 1 ? "" : "s"} in ${r.files} settings files. The ticked ones work and are the newest of their kind.`;
}

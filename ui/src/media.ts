// The media stage: a picture Darling made, or a video or song it was asked to play, shown
// where the reactor is, with the side panels folded away to give it room (like JARVIS
// putting something up on the glass). The reply text stays underneath, so Darling can ask
// "do you like it?" and the user answers as usual. Esc, the close button or "close it"
// take it away.

import { backend, mediaUrl } from "./backend";
import { makeRoom } from "./panels";
import { place, springTo } from "./springs";

export interface Media {
  kind: "image" | "video" | "audio";
  path: string;
  title: string;
  caption?: string | null;
  /** Seconds into a video or song. */
  start?: number;
}

const $ = <T extends HTMLElement = HTMLElement>(sel: string) =>
  document.querySelector<T>(sel)!;

const stage = $("#media");
const frame = $("#media-frame");
const title = $("#media-title");
const caption = $("#media-caption");
const note = $("#media-note");
const external = $<HTMLButtonElement>("#media-external");
const reactor = $(".reactor-wrap");
let lastFocus: HTMLElement | null = null;

export const mediaOpen = () => !stage.hidden;

function player(m: Media): HTMLElement {
  const src = mediaUrl(m.path);
  if (m.kind === "image") {
    const img = document.createElement("img");
    img.src = src;
    img.alt = m.caption || m.title;
    img.decoding = "async";
    return img;
  }
  const el = document.createElement(m.kind === "video" ? "video" : "audio");
  el.src = src;
  el.controls = true;
  el.autoplay = true;
  el.preload = "auto";
  if (el instanceof HTMLVideoElement) el.playsInline = true;
  if (m.start)
    el.addEventListener(
      "loadedmetadata",
      () => (el.currentTime = Math.min(m.start!, el.duration || m.start!)),
      { once: true },
    );
  el.addEventListener("error", () => {
    note.textContent =
      "This file's format can't play inside Darling. Open it in your usual player instead.";
    external.hidden = false;
  });
  return el;
}

/** Puts a picture, video or song on the stage (replacing what's there). */
export function showMedia(m: Media) {
  const replacing = !stage.hidden;
  stop();
  frame.dataset.kind = m.kind;
  frame.replaceChildren(player(m));
  title.textContent = m.title;
  caption.textContent = m.caption ?? "";
  caption.hidden = !m.caption;
  note.textContent = "";
  external.hidden = true;
  stage.setAttribute(
    "aria-label",
    m.kind === "image" ? `Picture: ${m.title}` : `Playing: ${m.title}`,
  );
  makeRoom(true);
  if (!replacing) {
    lastFocus = document.activeElement as HTMLElement | null;
    stage.hidden = false;
    place(stage, { opacity: 0, scale: 0.97 });
  }
  springTo(stage, { opacity: 1, scale: 1, response: 0.42, damping: 0.9 });
  springTo(reactor, { opacity: 0.12, response: 0.4 });
}

/** Pauses whatever is playing and lets the browser drop the file. */
function stop() {
  frame.querySelectorAll<HTMLMediaElement>("video, audio").forEach((el) => {
    el.pause();
    el.removeAttribute("src");
    el.load();
  });
}

export function closeMedia() {
  if (stage.hidden) return;
  stop();
  makeRoom(false);
  springTo(reactor, { opacity: 1, response: 0.4 });
  springTo(stage, {
    opacity: 0,
    scale: 0.97,
    response: 0.3,
    onDone: () => {
      stage.hidden = true;
      frame.replaceChildren();
    },
  });
  lastFocus?.focus();
}

$("#media-close").addEventListener("click", closeMedia);
external.addEventListener("click", async () => {
  try {
    await backend.invoke("open_shown");
    closeMedia();
  } catch (e) {
    note.textContent = String(e);
  }
});

backend.listen<Media>("media", showMedia);
backend.listen("media_close", closeMedia);

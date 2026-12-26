// Consistent 1.5px-stroke geometric inline SVG icons (zero text-glyph arrows/symbols).

export type IconName =
  | "arrowDown"
  | "arrowUp"
  | "arrowRight"
  | "externalLink"
  | "chevronRight"
  | "cornerDownLeft"
  | "check"
  | "x"
  | "alert"
  | "circle"
  | "circleDot"
  | "slash"
  | "sparkle"
  | "bot"
  | "layers"
  | "terminal"
  | "file"
  | "search"
  | "globe"
  | "eye"
  | "mouse"
  | "clock"
  | "stop";

const PATHS: Record<IconName, string> = {
  arrowDown: '<path d="M8 3v10m0 0-3.5-3.5M8 13l3.5-3.5"/>',
  arrowUp: '<path d="M8 13V3m0 0L4.5 6.5M8 3l3.5 3.5"/>',
  arrowRight: '<path d="M3 8h10m0 0-3.5-3.5M13 8l-3.5 3.5"/>',
  externalLink:
    '<path d="M9.5 3H13v3.5M13 3 7.5 8.5M12 9.5V12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1h2.5"/>',
  chevronRight: '<path d="M6 3.5 10.5 8 6 12.5"/>',
  cornerDownLeft: '<path d="M13 3v5a2 2 0 0 1-2 2H4m3-3-3 3 3 3"/>',
  check: '<path d="M3.2 8.4 6.5 11.7 12.8 4.6"/>',
  x: '<path d="M4 4l8 8M12 4l-8 8"/>',
  alert: '<path d="M8 3.2 14 13H2L8 3.2Zm0 4v2.6M8 11.2v.1"/>',
  circle: '<circle cx="8" cy="8" r="5"/>',
  circleDot:
    '<circle cx="8" cy="8" r="5"/><circle cx="8" cy="8" r="1.8" fill="currentColor" stroke="none"/>',
  slash: '<circle cx="8" cy="8" r="5"/><path d="M4.5 11.5l7-7"/>',
  sparkle:
    '<path d="M8 2.2 9.3 6.7 13.8 8 9.3 9.3 8 13.8 6.7 9.3 2.2 8 6.7 6.7 8 2.2Z"/>',
  bot: '<rect x="3" y="5" width="10" height="8" rx="2"/><path d="M8 2.5V5M6 9h.1M10 9h.1M6 11h4"/>',
  layers:
    '<path d="M8 2.5 13.5 5.5 8 8.5 2.5 5.5 8 2.5ZM2.5 8.5 8 11.5l5.5-3M2.5 11.2 8 14.2l5.5-3"/>',
  terminal: '<path d="M3.2 5 6.8 8l-3.6 3M8 11.5h4.8"/>',
  file: '<path d="M4.5 2.5h4.8l3.2 3.2v7.8a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-10a1 1 0 0 1 1-1ZM9 2.5v3.5h3.5"/>',
  search: '<circle cx="7.2" cy="7.2" r="4.2"/><path d="M10.4 10.4 13.5 13.5"/>',
  globe:
    '<circle cx="8" cy="8" r="5.5"/><path d="M2.5 8h11M8 2.5c1.7 1.8 1.7 9.2 0 11M8 2.5c-1.7 1.8-1.7 9.2 0 11"/>',
  eye: '<path d="M1.8 8s2.4-4 6.2-4 6.2 4 6.2 4-2.4 4-6.2 4-6.2-4-6.2-4Z"/><circle cx="8" cy="8" r="1.9"/>',
  mouse:
    '<rect x="4.2" y="2.5" width="7.6" height="11" rx="3.8"/><path d="M8 5.2v2.4"/>',
  clock: '<circle cx="8" cy="8" r="5.5"/><path d="M8 4.8V8l2.4 1.5"/>',
  stop: '<rect x="4.5" y="4.5" width="7" height="7" rx="1.2"/>',
};

const SVG_NS = "http://www.w3.org/2000/svg";

export function svgIcon(name: IconName, extraClass = ""): SVGSVGElement {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", extraClass ? `ui-icon ${extraClass}` : "ui-icon");
  svg.innerHTML = PATHS[name];
  return svg;
}

export function iconForTool(name: string): IconName {
  if (name === "delegate" || name === "agents") return "bot";
  if (name === "dispatch") return "layers";
  if (name === "run_shell" || name === "process" || name === "processes")
    return "terminal";
  if (
    name === "read_file" ||
    name === "write_file" ||
    name === "edit_file" ||
    name === "apply_patch" ||
    name === "list_dir" ||
    name === "find_files" ||
    name === "search_files"
  )
    return "file";
  if (name === "web_search" || name === "find_apps") return "search";
  if (name === "read_page" || name === "open_url") return "globe";
  if (
    name === "look_at_screen" ||
    name === "take_screenshot" ||
    name === "inspect_media" ||
    name === "ocr"
  )
    return "eye";
  if (name === "ui" || name === "type_text" || name === "press_keys")
    return "mouse";
  if (name === "set_timer" || name === "remind") return "clock";
  return "sparkle";
}

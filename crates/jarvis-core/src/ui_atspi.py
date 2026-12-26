#!/usr/bin/env python3
"""Darling's eyes and hands inside other apps on Linux, through AT-SPI (the accessibility
bus GNOME exposes to screen readers).

    ui_atspi.py read  '{"window": "firefox"}'       -> the window's controls and text
    ui_atspi.py act   '{"key": ..., "op": "click"}'  -> does it, reads the result back

Prints one JSON object. Never prints the contents of password fields. Stdlib + PyGObject
only (Ubuntu ships both).
"""

import json
import sys
import time

try:
    import gi

    gi.require_version("Atspi", "2.0")
    from gi.repository import Atspi
except Exception as e:  # pragma: no cover - depends on the machine
    print(json.dumps({"ok": False, "error": f"AT-SPI unavailable: {e}"}))
    sys.exit(0)

S = Atspi.StateType
ROLE_KEEP = {
    "push button",
    "toggle button",
    "check box",
    "radio button",
    "menu item",
    "check menu item",
    "radio menu item",
    "menu",
    "combo box",
    "entry",
    "text",
    "password text",
    "link",
    "page tab",
    "list item",
    "tree item",
    "slider",
    "spin button",
    "search box",
    "editbar",
    "button",
    "switch",
    "toggle",
    "icon",
    "table cell",
    "option",
    "tab",
}
TEXT_ROLES = {
    "label",
    "heading",
    "paragraph",
    "static",
    "text",
    "caption",
    "status bar",
    "notification",
    "alert",
    "tooltip",
    "document web",
    "document text",
    "section",
    "article",
    "block quote",
    "list item",
    "cell",
    "table cell",
}
MAX_ELEMENTS = 300
MAX_TEXT = 2500
MAX_NODES = 6000


def safe(f, default=None):
    try:
        return f()
    except Exception:
        return default


# Shell chrome, window frames and Darling itself are never the app the user means.
SKIP_APPS = {
    "gnome-shell",
    "mutter-x11-frames",
    "gjs",
    "jarvis",
    "darling",
    "xdg-desktop-portal-gtk",
}


def windows():
    desk = Atspi.get_desktop(0)
    for i in range(safe(desk.get_child_count, 0)):
        app = safe(lambda: desk.get_child_at_index(i))
        if app is None or (safe(app.get_name, "") or "").lower() in SKIP_APPS:
            continue
        for j in range(safe(app.get_child_count, 0)):
            w = safe(lambda: app.get_child_at_index(j))
            if w is not None:
                yield app, j, w


def find_window(query):
    q = (query or "").strip().lower()
    hits = []
    for app, j, w in windows():
        name = safe(w.get_name, "") or ""
        app_name = safe(app.get_name, "") or ""
        if "darling" in name.lower():
            continue
        ss = safe(w.get_state_set)
        if q:
            if (
                name
                and (q in name.lower() or name.lower() in q)
                or q in app_name.lower()
            ):
                hits.append((0 if ss and ss.contains(S.ACTIVE) else 1, app, j, w))
        elif ss and ss.contains(S.ACTIVE):
            return app, j, w
    if hits:
        hits.sort(key=lambda h: h[0])
        return hits[0][1:]
    return None


def extents(a):
    r = safe(lambda: a.get_extents(Atspi.CoordType.SCREEN))
    if r is None:
        return None
    return [r.x, r.y, r.width, r.height]


def actions(a):
    n = safe(a.get_n_actions, 0) or 0
    return [safe(lambda k=k: a.get_action_name(k), "") or "" for k in range(n)]


def text_of(a):
    n = safe(a.get_character_count, 0) or 0
    if n <= 0:
        return ""
    return safe(lambda: a.get_text(0, min(n, 2000)), "") or ""


def text_tail(a, chars=800):
    n = safe(a.get_character_count, 0) or 0
    if n <= 0:
        return ""
    return safe(lambda: a.get_text(max(0, n - chars), n), "") or ""


def state_names(ss):
    out = []
    for name, st in (
        ("focused", S.FOCUSED),
        ("checked", S.CHECKED),
        ("selected", S.SELECTED),
        ("expanded", S.EXPANDED),
        ("editable", S.EDITABLE),
    ):
        if ss.contains(st):
            out.append(name)
    if not ss.contains(S.SENSITIVE) or not ss.contains(S.ENABLED):
        out.append("disabled")
    return out


def rects_intersect(a, b):
    if not a or not b:
        return True
    return (
        a[0] < b[0] + b[2]
        and a[0] + a[2] > b[0]
        and a[1] < b[1] + b[3]
        and a[1] + a[3] > b[1]
    )


def attrs_of(a):
    raw = safe(a.get_attributes, None)
    return raw if isinstance(raw, dict) else {}


def describe(a, role, name, ss, key, win_rect=None):
    acts = [x for x in actions(a) if x]
    rect = extents(a)
    attrs = attrs_of(a)
    auto_id = attrs.get("id") or attrs.get("html-id") or ""
    cls = attrs.get("class") or ""
    placeholder = attrs.get("placeholder-text") or ""
    el = {
        "key": key,
        "role": role,
        "name": name[:120],
        "states": state_names(ss),
        "rect": rect,
        "actions": acts[:6],
        "on_screen": rects_intersect(rect, win_rect) if rect and win_rect else True,
    }
    if auto_id:
        el["automation_id"] = str(auto_id)[:120]
    if cls:
        el["class_name"] = str(cls)[:120]
    if placeholder:
        el["placeholder"] = str(placeholder)[:120]
    if role == "password text":
        el["value"] = "(hidden)"
        el["secret"] = True
    elif role in ("slider", "spin button"):
        v = safe(a.get_current_value)
        if v is not None:
            el["value"] = str(v)
        else:
            el["value"] = text_of(a)[:200]
    elif ss.contains(S.EDITABLE) or role in (
        "entry",
        "text",
        "search box",
        "combo box",
    ):
        el["value"] = text_of(a)[:200]
    elif role == "terminal":
        el["value"] = text_tail(a).rstrip()
    return el


def walk(window, deadline):
    elements, texts, seen = [], [], [0]
    tlen = [0]
    win_rect = extents(window)

    def visit(node, path, depth):
        if (
            depth > 40
            or len(elements) >= MAX_ELEMENTS
            or seen[0] > MAX_NODES
            or time.time() > deadline
        ):
            return
        n = safe(node.get_child_count, 0) or 0
        for i in range(min(n, 800)):
            c = safe(lambda: node.get_child_at_index(i))
            if c is None:
                continue
            seen[0] += 1
            ss = safe(c.get_state_set)
            if ss is None or not (ss.contains(S.SHOWING) or ss.contains(S.VISIBLE)):
                continue
            role = safe(c.get_role_name, "") or ""
            name = (safe(c.get_name, "") or "").strip()
            p = path + [i]
            interactive = (
                role in ROLE_KEEP
                or ss.contains(S.EDITABLE)
                or (
                    ss.contains(S.FOCUSABLE)
                    and actions(c)
                    and role
                    not in ("frame", "panel", "filler", "scroll pane", "document web")
                )
            )
            if interactive and (
                name
                or role in ("entry", "text", "password text", "search box", "combo box")
                or ss.contains(S.EDITABLE)
            ):
                elements.append(describe(c, role, name, ss, p, win_rect))
            elif role in TEXT_ROLES and tlen[0] < MAX_TEXT:
                t = name or (
                    text_of(c) if role not in ("document web", "section") else ""
                )
                t = " ".join(t.split())
                if t and (not texts or texts[-1] != t):
                    texts.append(t[:300])
                    tlen[0] += len(t)
            visit(c, p, depth + 1)

    visit(window, [], 0)
    return elements, texts, seen[0]


def resolve(key):
    """key = {"pid": app pid, "w": window index, "path": [child indices]}."""
    for app, j, w in windows():
        if safe(app.get_process_id) == key.get("pid") and j == key.get("w"):
            node = w
            for i in key.get("path", []):
                node = safe(lambda: node.get_child_at_index(i))
                if node is None:
                    return None
            return node
    return None


def read(args):
    found = find_window(args.get("window"))
    if not found:
        q = args.get("window")
        return {
            "ok": False,
            "error": f'No window matches "{q}".' if q else "No active window found.",
        }
    app, j, w = found
    deadline = time.time() + float(args.get("budget", 5))
    elements, texts, seen = walk(w, deadline)
    pid = safe(app.get_process_id)
    for e in elements:
        e["key"] = {"pid": pid, "w": j, "path": e["key"]}
    return {
        "ok": True,
        "window": safe(w.get_name, "") or "",
        "app": safe(app.get_name, "") or "",
        "elements": elements,
        "text": texts,
        "nodes": seen,
        "partial": time.time() > deadline,
    }


def act(args):
    key = args.get("key") or {}
    node = resolve(key)
    if node is None:
        return {
            "ok": False,
            "error": "That control is gone; the window changed. Read it again.",
        }
    want = args.get("expect") or {}
    role = safe(node.get_role_name, "") or ""
    name = (safe(node.get_name, "") or "").strip()
    if (
        want.get("role")
        and want["role"] != role
        or (want.get("name") and want["name"][:120] != name[:120])
    ):
        return {
            "ok": False,
            "error": "The window changed since it was read. Read it again.",
        }
    op = args.get("op")
    out = {"ok": True, "role": role, "name": name}
    if op == "click":
        names = actions(node)
        for pref in ("click", "press", "activate", "jump", "toggle", "open", "select"):
            if pref in names:
                out["ok"] = bool(safe(lambda: node.do_action(names.index(pref)), False))
                out["via"] = pref
                break
        else:
            out["ok"] = False
            out["via"] = "none"
            out["rect"] = extents(node)
    elif op == "focus":
        out["ok"] = bool(safe(node.grab_focus, False))
    elif op == "set_text":
        if role == "password text":
            return {
                "ok": False,
                "error": "Darling never types into password fields; ask the user to type it.",
            }
        text = args.get("text", "")
        if safe(lambda: node.set_text_contents(text), None) is None:
            out["ok"] = False
            out["via"] = "none"
            out["rect"] = extents(node)
        else:
            time.sleep(0.15)
            got = text_of(node)
            out["value"] = got[:200]
            out["ok"] = got == text
            out["via"] = "editable-text"
    elif op == "toggle":
        ss0 = safe(node.get_state_set)
        want_checked = args.get("checked")
        already = bool(ss0 and ss0.contains(S.CHECKED))
        if want_checked is not None and bool(want_checked) == already:
            out["via"] = "noop"
        else:
            names = actions(node)
            for pref in ("toggle", "click", "press", "activate", "select"):
                if pref in names:
                    out["ok"] = bool(
                        safe(lambda: node.do_action(names.index(pref)), False)
                    )
                    out["via"] = pref
                    break
            else:
                out["ok"] = False
                out["via"] = "none"
                out["rect"] = extents(node)
    elif op == "select":
        label = str(args.get("text") or "").strip().lower()
        selected = False
        if label:
            n = safe(node.get_child_count, 0) or 0
            for i in range(min(n, 200)):
                ch = safe(lambda k=i: node.get_child_at_index(k))
                cname = (safe(ch.get_name, "") or "").strip().lower() if ch else ""
                if ch and label in cname:
                    names = actions(ch)
                    if names:
                        selected = bool(safe(lambda: ch.do_action(0), False))
                    if not selected:
                        selected = bool(safe(lambda: node.select_child(i), False))
                    break
        if selected:
            out["via"] = "select"
        else:
            names = actions(node)
            if "select" in names:
                out["ok"] = bool(
                    safe(lambda: node.do_action(names.index("select")), False)
                )
                out["via"] = "select-action"
            else:
                out["ok"] = False
                out["via"] = "none"
                out["rect"] = extents(node)
    elif op in ("expand", "collapse"):
        names = actions(node)
        want_names = (
            (op, "toggle", "open", "click", "press")
            if op == "expand"
            else (op, "toggle", "close", "click", "press")
        )
        for pref in want_names:
            if pref in names:
                out["ok"] = bool(safe(lambda: node.do_action(names.index(pref)), False))
                out["via"] = pref
                break
        else:
            out["ok"] = False
            out["via"] = "none"
            out["rect"] = extents(node)
    elif op == "set_value":
        val = args.get("value")
        try:
            num = float(val)
            out["ok"] = bool(safe(lambda: node.set_current_value(num), False))
            out["via"] = "value"
            out["value"] = num
        except Exception:
            out["ok"] = False
            out["error"] = "set_value requires a numeric value."
    elif op == "scroll_into_view":
        scroll_type = getattr(Atspi.ScrollType, "ANYWHERE", 6)
        ok = safe(lambda: node.scroll_to(scroll_type), None)
        out["ok"] = bool(ok) if ok is not None else False
        out["via"] = "scroll_to"
    elif op == "rect":
        out["rect"] = extents(node)
    else:
        return {"ok": False, "error": f"unknown op {op}"}
    time.sleep(0.15)
    ss = safe(node.get_state_set)
    if ss is not None:
        out["states"] = state_names(ss)
    return out


def list_windows():
    out = []
    for app, j, w in windows():
        ss = safe(w.get_state_set)
        pid = safe(app.get_process_id, 0) or 0
        out.append(
            {
                "id": f"0x{((pid << 8) + j):x}",
                "class": safe(app.get_name, "") or "",
                "title": safe(w.get_name, "") or "",
                "active": bool(ss and ss.contains(S.ACTIVE)),
                "rect": extents(w),
            }
        )
    return {"ok": True, "windows": out}


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else "read"
    args = json.loads(sys.argv[2]) if len(sys.argv) > 2 else {}
    try:
        if cmd == "read":
            res = read(args)
        elif cmd == "windows":
            res = list_windows()
        else:
            res = act(args)
    except Exception as e:  # never a traceback on stdout
        res = {"ok": False, "error": f"{type(e).__name__}: {e}"}
    print(json.dumps(res))


if __name__ == "__main__":
    main()

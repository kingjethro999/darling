import { convertFileSrc, invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { resolveSeason, type ThemePref } from "./season";

type Handler<T> = (payload: T) => void;
type WindowOp = "minimize" | "toggleMaximize" | "close";

interface Backend {
  invoke<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  listen<T>(event: string, fn: Handler<T>): void;
  window(op: WindowOp): Promise<void>;
}

const inTauri = "__TAURI_INTERNALS__" in window;

/** A file on disk as a URL the HUD can load: through the asset protocol in the app (the
 *  shell opens only the file it was asked to show); in the browser preview paths are
 *  already URLs. */
export const mediaUrl = (path: string) =>
  inTauri ? convertFileSrc(path) : path;

const tauri: Backend = {
  invoke: (cmd, args) => tauriInvoke(cmd, args),
  listen: (event, fn) => void tauriListen(event, (e) => fn(e.payload as never)),
  window: async (op) => {
    const w = getCurrentWindow();
    if (op === "minimize") await w.minimize();
    else if (op === "toggleMaximize") await w.toggleMaximize();
    else await w.close();
  },
};

const previewKeys = () =>
  (
    [
      ["VENICE_API_KEY", "Venice AI", "provider", "uncensored", []],
      ["NOTRACK_API_KEY", "NoTrack", "provider", "uncensored", ["sk-notrack-"]],
      ["GROQ_API_KEY", "Groq", "provider", "recommended", ["gsk_"]],
      ["NVIDIA_API_KEY", "NVIDIA", "provider", "recommended", ["nvapi-"]],
      [
        "OPENROUTER_API_KEY",
        "OpenRouter",
        "provider",
        "recommended",
        ["sk-or-"],
      ],
      ["GEMINI_API_KEY", "Google Gemini", "provider", "recommended", ["AIza"]],
      ["OPENAI_API_KEY", "OpenAI", "provider", "optional", ["sk-"]],
      [
        "ANTHROPIC_API_KEY",
        "Anthropic Claude",
        "provider",
        "optional",
        ["sk-ant-"],
      ],
      ["TAVILY_API_KEY", "Tavily", "tool", "optional", ["tvly-"]],
      ["FIRECRAWL_API_KEY", "Firecrawl", "tool", "optional", ["fc-"]],
      ["EXA_API_KEY", "Exa", "tool", "optional", []],
      ["JINA_API_KEY", "Jina", "tool", "optional", ["jina_"]],
      ["YOU_API_KEY", "You.com", "tool", "optional", ["ydc-"]],
      ["TINYFISH_API_KEY", "TinyFish", "tool", "optional", ["sk-tinyfish-"]],
      ["ZENROWS_API_KEY", "ZenRows", "tool", "optional", []],
      ["OCR_API_KEY", "OCR.space", "tool", "optional", []],
    ] as const
  ).map(([env, name, kind, tier, prefixes]) => ({
    env,
    name,
    purpose: `What ${name} does for Darling (preview text).`,
    kind,
    tier,
    prefixes: [...prefixes],
    url: "https://example.invalid",
    set: env === "GROQ_API_KEY",
    hint: env === "GROQ_API_KEY" ? "…x9Qa" : null,
  }));

/** Made-up keys for the preview's key look: masked tails and lengths only, like the app. */
const previewFound = () => {
  const keys = (
    [
      ["GROQ_API_KEY", "Groq", "~/.bashrc", "…a7Fq", 56, "active", true],
      [
        "NVIDIA_API_KEY",
        "NVIDIA",
        "~/projects/bot/.env",
        "…Lm2Q",
        70,
        "active",
        true,
      ],
      [
        "OPENROUTER_API_KEY",
        "OpenRouter",
        "~/.codex/config.toml",
        "…9c1e",
        73,
        "active",
        true,
      ],
      [
        "OPENROUTER_API_KEY",
        "OpenRouter",
        "~/projects/old/.env",
        "…04ab",
        73,
        "active",
        false,
      ],
      [
        "GEMINI_API_KEY",
        "Google Gemini",
        "~/projects/site/.env",
        "…kT0w",
        39,
        "rejected",
        false,
      ],
      ["TAVILY_API_KEY", "Tavily", "~/.zshrc", "…Rr8d", 58, "active", true],
      ["JINA_API_KEY", "Jina", "environment", "…uP3x", 65, "unchecked", true],
    ] as const
  ).map(([env, name, source, hint, len, status, pick], id) => ({
    id,
    env,
    name,
    var: env,
    source,
    also: id === 0 ? 1 : 0,
    hint,
    len,
    saved: false,
    status,
    pick,
  }));
  return { files: 21, keys };
};

/** Browser-only stand-in so the HUD can be previewed with `npm run ui:dev`. Never used in the app. */
function preview(): Backend {
  const handlers = new Map<string, Handler<unknown>[]>();
  const emit = (event: string, payload: unknown) =>
    handlers.get(event)?.forEach((h) => h(payload));
  let turn = 0;
  // The mock team waiting on an ask_user answer.
  let pendingAnswer: ((answer: string | null) => void) | null = null;
  const prefs = {
    name: "",
    voice: "female",
    wake_word: true,
    wake_sensitivity: "medium",
    autopilot: true,
    learning: true,
    proactive: true,
    follow_up: true,
    duck_audio: true,
    spoken: true,
    onboarded: false,
    admin: false,
    wake_ready: true,
    voice_input: true,
    providers: ["groq"],
    online: true,
    local_model: null as string | null,
    mic: "",
    language: "",
    vocabulary: [] as string[],
    start_at_login: false,
    persona: "",
    uncensored: false,
    can_uncensor: true,
    uncensored_providers: ["Venice", "NoTrack", "APIsFreeLLM (free)"],
    panels: "collapsible",
    theme: "auto" as ThemePref,
    season: resolveSeason("auto"),
    auto_update: true,
  };
  let vol = 42;
  let bri = 63;
  const stats = () => ({
    cpu: 18 + Math.random() * 20,
    ram: 71 + Math.random() * 3,
    ram_used_gb: 11.1,
    ram_total_gb: 15.5,
    disk: 64,
    disk_free_gb: 148,
    battery: { percent: 100, status: "Full" },
    down_kbs: Math.random() * 900,
    up_kbs: Math.random() * 90,
    volume: { percent: vol, muted: false },
    brightness: bri,
    load: 1.2,
    uptime_h: 5.4,
    host: "preview",
    cores: 4,
  });
  return {
    async invoke<T>(cmd: string, args?: Record<string, unknown>) {
      if (cmd === "stats") return stats() as T;
      if (cmd === "get_prefs") return { ...prefs } as T;
      if (cmd === "save_prefs") {
        const patch = { ...(args?.patch as Record<string, unknown>) };
        // The shell parses the vocabulary field the same way.
        if (typeof patch.vocabulary === "string")
          patch.vocabulary = patch.vocabulary
            .split(/[,;\n]/)
            .map((w) => w.trim().replace(/\s+/g, " "))
            .filter(
              (w, i, all) =>
                w &&
                w.length <= 40 &&
                all.findIndex((x) => x.toLowerCase() === w.toLowerCase()) === i,
            )
            .slice(0, 60);
        Object.assign(prefs, patch);
        if (typeof patch.theme === "string") {
          prefs.season = resolveSeason(patch.theme as ThemePref);
        }
        return { ...prefs } as T;
      }
      if (cmd === "lock_admin") {
        prefs.admin = false;
        return { ...prefs } as T;
      }
      if (cmd === "unlock_admin") {
        await new Promise((r) => setTimeout(r, 600));
        if (args?.password !== "preview") throw "Incorrect password.";
        prefs.admin = true;
        return { ...prefs } as T;
      }
      if (cmd === "keys_status") return previewKeys() as T;
      if (cmd === "save_key") {
        await new Promise((r) => setTimeout(r, 700));
        const v = String(args?.value ?? "");
        if (args?.env === "GROQ_API_KEY" && !v.startsWith("gsk_"))
          throw 'Groq keys start with "gsk_". Check you copied the whole key.';
        return (args?.env === "GROQ_API_KEY") as T;
      }
      if (cmd === "seek_keys") {
        await new Promise((r) => setTimeout(r, 1400));
        return previewFound() as T;
      }
      if (cmd === "import_keys") {
        await new Promise((r) => setTimeout(r, 400));
        const ids = (args?.ids as number[]) ?? [];
        return previewFound()
          .keys.filter((k) => ids.includes(k.id))
          .map((k) => k.name) as T;
      }
      if (cmd === "local_servers") {
        await new Promise((r) => setTimeout(r, 500));
        return [
          {
            name: "Ollama",
            base: "http://127.0.0.1:11434/v1",
            models: ["llama3.2:3b", "qwen3:8b"],
          },
        ] as T;
      }
      if (cmd === "save_local_model") {
        await new Promise((r) => setTimeout(r, 500));
        return true as T;
      }
      if (cmd === "remove_local_model") return undefined as T;
      if (cmd === "check_for_updates")
        return "Preview mode — update checks run inside the desktop app." as T;
      if (cmd === "save_diagnostics")
        return "/home/you/Downloads/darling-diagnostics-20261216-0900.log" as T;
      if (cmd === "list_mics")
        return [
          { id: "alsa_input.pci-analog", name: "Built-in Audio Analog Stereo" },
          { id: "alsa_input.usb-yeti", name: "Yeti Stereo Microphone" },
        ] as T;
      if (cmd === "list_agents") return [] as T;
      if (cmd === "stop_agent") return undefined as T;
      if (cmd === "set_volume") vol = Number(args?.percent);
      if (cmd === "set_brightness") bri = Number(args?.percent);
      if (
        cmd === "ask" &&
        /\b(code|build|fix|refactor|project)\b/i.test(String(args?.text))
      ) {
        // A big job: show the deep team's plan → work → review cycle.
        const t = ++turn;
        const at = (ms: number, e: Record<string, unknown>) =>
          setTimeout(() => emit("agent", { turn: t, ...e }), ms);
        emit("agent", { kind: "start", turn: t });
        at(200, {
          kind: "tool_start",
          id: "d1",
          name: "delegate",
          args: { task: String(args?.text) },
        });
        at(300, {
          kind: "phase",
          phase: "planning",
          model: "meta/muse-ember-1.1:free",
        });
        const steps = [
          "Run the build and read the error",
          "Edit the broken file",
          "Rebuild and run the tests",
        ];
        at(1100, { kind: "plan", goal: "Fix the failing build", steps });
        // The worker ticks the plan off as it goes: step n in progress, those before done.
        const tick = (ms: number, n: number) =>
          at(ms, {
            kind: "checklist",
            items: steps.map((content, i) => ({
              id: String(i + 1),
              content,
              status: i < n ? "completed" : i === n ? "in_progress" : "pending",
            })),
          });
        tick(1350, 0);
        tick(2450, 1);
        tick(2950, 2);
        tick(3950, 3);
        at(1200, {
          kind: "phase",
          phase: "working",
          model: "recursive/flint-v1.1:free",
        });
        at(1400, {
          kind: "tool_start",
          id: "w1",
          name: "run_shell",
          args: { command: "cargo build" },
        });
        at(2300, {
          kind: "tool_end",
          id: "w1",
          name: "run_shell",
          ok: false,
          summary: "error[E0308]: mismatched types",
        });
        at(2500, {
          kind: "tool_start",
          id: "w2",
          name: "edit_file",
          args: { path: "~/proj/src/main.rs" },
        });
        at(2900, {
          kind: "tool_end",
          id: "w2",
          name: "edit_file",
          ok: true,
          summary: "~/proj/src/main.rs",
        });
        at(3000, {
          kind: "tool_start",
          id: "w3",
          name: "run_shell",
          args: { command: "cargo test" },
        });
        at(3900, {
          kind: "tool_end",
          id: "w3",
          name: "run_shell",
          ok: true,
          summary: "Done",
        });
        at(4000, {
          kind: "phase",
          phase: "reviewing",
          model: "meta/muse-ember-1.1:free",
        });
        at(4600, {
          kind: "tool_end",
          id: "d1",
          name: "delegate",
          ok: true,
          summary: "pass",
        });
        const reply =
          "[chuckle] Fixed it. One type mismatch in main.rs; the build and all tests pass now.";
        at(4700, { kind: "token", text: reply });
        at(4800, { kind: "done", text: reply, provider: "groq" });
        return undefined as T;
      }
      if (cmd === "ask" && /\b(send|email)\b/i.test(String(args?.text))) {
        // A question mid-job: the team asks which account, then carries on.
        const t = ++turn;
        emit("agent", { kind: "start", turn: t });
        setTimeout(
          () =>
            emit("question", {
              id: 900 + t,
              question: "Which account should I send it from?",
              choices: [
                "Work (sam@work.example)",
                "Personal (sam@home.example)",
              ],
            }),
          600,
        );
        pendingAnswer = (answer) => {
          const reply = answer
            ? `Sent from ${answer.replace(/ \(.*\)$/, "")}.`
            : "No answer, so I didn't send it.";
          emit("agent", { kind: "token", turn: t, text: reply });
          emit("agent", {
            kind: "done",
            turn: t,
            text: reply,
            provider: "groq",
          });
        };
        return undefined as T;
      }
      if (cmd === "answer_question") {
        emit("confirm_closed", args?.id);
        pendingAnswer?.((args?.answer as string | null) ?? null);
        pendingAnswer = null;
        return undefined as T;
      }
      if (
        cmd === "ask" &&
        /\b(logo|picture|image|draw)\b/i.test(String(args?.text))
      ) {
        // make_image: the picture goes up on the media stage, then Darling asks.
        const t = ++turn;
        const at = (ms: number, e: Record<string, unknown>) =>
          setTimeout(() => emit("agent", { turn: t, ...e }), ms);
        emit("agent", { kind: "start", turn: t });
        at(200, {
          kind: "tool_start",
          id: "i1",
          name: "make_image",
          args: { prompt: String(args?.text) },
        });
        setTimeout(
          () =>
            emit("media", {
              kind: "image",
              path: "/logo.svg",
              title: "Your picture",
              caption: String(args?.text),
            }),
          1600,
        );
        at(1650, {
          kind: "tool_end",
          id: "i1",
          name: "make_image",
          ok: true,
          summary: "~/Pictures/Darling/your-picture.jpg",
        });
        const reply = "Here it is, on screen. Do you like it?";
        at(1800, { kind: "token", text: reply });
        at(1900, { kind: "done", text: reply, provider: "nvidia" });
        return undefined as T;
      }
      if (cmd === "open_shown") return undefined as T;
      if (cmd === "ask") {
        const t = ++turn;
        emit("agent", { kind: "start", turn: t });
        setTimeout(
          () =>
            emit("agent", {
              kind: "tool_start",
              turn: t,
              id: "p1",
              name: "system_status",
              args: {},
            }),
          250,
        );
        setTimeout(
          () =>
            emit("agent", {
              kind: "tool_end",
              turn: t,
              id: "p1",
              name: "system_status",
              ok: true,
              summary: "Done",
            }),
          420,
        );
        const words =
          "Preview mode. The interface is live, but the system link only exists inside the desktop app.".split(
            /(?<= )/,
          );
        words.forEach((w, i) =>
          setTimeout(
            () => emit("agent", { kind: "token", turn: t, text: w }),
            600 + i * 45,
          ),
        );
        setTimeout(
          () =>
            emit("agent", {
              kind: "done",
              turn: t,
              text: words.join(""),
              provider: "groq",
            }),
          700 + words.length * 45,
        );
      }
      return undefined as T;
    },
    listen(event, fn) {
      handlers.set(event, [
        ...(handlers.get(event) ?? []),
        fn as Handler<unknown>,
      ]);
    },
    async window() {},
  };
}

export const backend: Backend = inTauri ? tauri : preview();

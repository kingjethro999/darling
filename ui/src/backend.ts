import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";

type Handler<T> = (payload: T) => void;
type WindowOp = "minimize" | "toggleMaximize" | "close";

interface Backend {
  invoke<T = unknown>(cmd: string, args?: Record<string, unknown>): Promise<T>;
  listen<T>(event: string, fn: Handler<T>): void;
  window(op: WindowOp): Promise<void>;
}

const inTauri = "__TAURI_INTERNALS__" in window;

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
  [
    [
      "GROQ_API_KEY",
      "Groq",
      "Fast main brain and voice transcription. Free tier.",
      "essential",
      "gsk_",
    ],
    [
      "GEMINI_API_KEY",
      "Google Gemini",
      "Long-context brain (1M tokens), screen reading and a backup voice. Free tier.",
      "recommended",
      "AIza",
    ],
    [
      "OPENAI_API_KEY",
      "OpenAI",
      "ChatGPT's models as a brain and for screen reading. Paid, billed to your OpenAI account.",
      "optional",
      "sk-",
    ],
    [
      "ANTHROPIC_API_KEY",
      "Anthropic Claude",
      "Claude as a brain and for screen reading. Paid, billed to your Anthropic account.",
      "optional",
      "sk-ant-",
    ],
    [
      "OPENROUTER_API_KEY",
      "OpenRouter",
      "Powers the deep team (free large-context models for coding and long tasks) and the Fish Audio voice.",
      "recommended",
      "sk-or-",
    ],
    [
      "TAVILY_API_KEY",
      "Tavily",
      "Sharper web search with sourced answers (search works without it). 1,000 free searches a month.",
      "optional",
      "tvly-",
    ],
    [
      "NVIDIA_API_KEY",
      "NVIDIA NIM",
      "Deep-reasoning backup brain (Nemotron). Free credits.",
      "optional",
      "nvapi-",
    ],
  ].map(([env, name, purpose, tier, prefix]) => ({
    env,
    name,
    purpose,
    tier,
    prefix,
    url: "https://example.invalid",
    set: env === "GROQ_API_KEY",
    hint: env === "GROQ_API_KEY" ? "…x9Qa" : null,
  }));

/** Browser-only stand-in so the HUD can be previewed with `npm run ui:dev`. Never used in the app. */
function preview(): Backend {
  const handlers = new Map<string, Handler<unknown>[]>();
  const emit = (event: string, payload: unknown) =>
    handlers.get(event)?.forEach((h) => h(payload));
  let turn = 0;
  const prefs = {
    name: "",
    voice: "female",
    wake_word: true,
    wake_sensitivity: "medium",
    autopilot: true,
    learning: true,
    proactive: true,
    follow_up: true,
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
    start_at_login: false,
    persona: "",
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
        Object.assign(prefs, args?.patch);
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
      if (cmd === "save_diagnostics")
        return "/home/you/Downloads/darling-diagnostics-20261216-0900.log" as T;
      if (cmd === "list_mics")
        return [
          { id: "alsa_input.pci-analog", name: "Built-in Audio Analog Stereo" },
          { id: "alsa_input.usb-yeti", name: "Yeti Stereo Microphone" },
        ] as T;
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
        at(1100, {
          kind: "plan",
          goal: "Fix the failing build",
          steps: [
            "Run the build and read the error",
            "Edit the broken file",
            "Rebuild and run the tests",
          ],
        });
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

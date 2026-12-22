//! Darling's deep team, for jobs too big for the quick voice brain.
//!
//! planner  → reads the task, memory and the skill catalog; writes a short plan (JSON).
//! worker   → carries the plan out with the full toolset: coding tools, skills, MCP.
//!            Code jobs run on the coder model, everything else on the tool-use model.
//! reviewer → checks the work against the task from the action log; on "fix", the worker
//!            gets one more round with the reviewer's issues.
//! learning → the reviewer may hand back one lesson: a fact for memory or a reusable
//!            procedure saved as a skill (Hermes' learning loop), so next time is faster.
//!
//! Each role runs on its own model chain (see [`crate::config::Team`]) with automatic
//! fallback to every other configured provider.

use crate::{
    agent::{Action, EMOTION_RULE, Emit, Event, LoopCfg, hostname, run_loop},
    config::Role,
    llm::Llm,
    tools::{self, Tools},
};
use serde_json::{Value, json};
use std::sync::Arc;

const WORK_STEPS: usize = 40;
const FIX_STEPS: usize = 20;
const CONTEXT_MESSAGES: usize = 8;

/// Pulls the first JSON object out of a model reply (tolerates code fences and chatter).
pub fn extract_json(text: &str) -> Option<Value> {
    let start = text.find('{')?;
    let bytes = text.as_bytes();
    let (mut depth, mut in_str, mut esc) = (0i32, false, false);
    for (i, &c) in bytes.iter().enumerate().skip(start) {
        if in_str {
            match (esc, c) {
                (true, _) => esc = false,
                (false, b'\\') => esc = true,
                (false, b'"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            b'"' => in_str = true,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return serde_json::from_str(&text[start..=i]).ok();
                }
            }
            _ => {}
        }
    }
    None
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max).collect();
    format!("{head}…")
}

/// The last few user/assistant exchanges, as plain text, so the team knows what "it" means.
fn recent_context(history: &[Value]) -> String {
    let lines: Vec<String> = history
        .iter()
        .filter(|m| {
            (m["role"] == "user" || m["role"] == "assistant")
                && m["content"].as_str().is_some_and(|c| !c.trim().is_empty())
        })
        .rev()
        .take(CONTEXT_MESSAGES)
        .map(|m| {
            format!(
                "{}: {}",
                m["role"].as_str().unwrap_or(""),
                clip(m["content"].as_str().unwrap_or(""), 600)
            )
        })
        .collect();
    lines.into_iter().rev().collect::<Vec<_>>().join("\n")
}

fn model_of(llm: &Llm, role: Role) -> String {
    llm.first_model(role)
}

pub struct Plan {
    pub goal: String,
    pub steps: Vec<String>,
    pub skills: Vec<String>,
    pub code: bool,
}

pub fn parse_plan(text: &str, task: &str, code_hint: bool) -> Plan {
    let v = extract_json(text).unwrap_or_default();
    let list = |k: &str| -> Vec<String> {
        v[k].as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut steps = list("steps");
    steps.truncate(8);
    if steps.is_empty() {
        steps.push(clip(task, 300));
    }
    Plan {
        goal: v["goal"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| clip(task, 200)),
        steps,
        skills: list("skills").into_iter().take(3).collect(),
        code: code_hint || v["kind"] == json!("code"),
    }
}

fn team_brief(tools: &Tools) -> String {
    let servers: Vec<String> = tools.mcp.servers().iter().map(|s| s.name.clone()).collect();
    format!(
        "Machine: \"{host}\" ({os}), home ~. Darling's own source code lives in its git repo (often ~/Desktop/jarvis) — you may improve it like any project.\n\
MCP servers: {servers}.\n{memory}\nSKILLS (expert playbooks; view one before that kind of work):\n{skills}",
        host = hostname(),
        os = crate::agent::os_brief(),
        servers = if servers.is_empty() {
            "none".into()
        } else {
            servers.join(", ")
        },
        memory = tools.memory.prompt_block(),
        skills = tools.skills.catalog(9_000),
    )
}

async fn plan(llm: &Llm, tools: &Tools, task: &str, context: &str, code_hint: bool) -> Plan {
    let system = format!(
        "You are the planner on Darling's team. Darling is a desktop AI with real tools: shell, files (read, write, exact edits, search), apps and windows, web search, screen vision, skills and MCP servers.\n\
Write a short plan the worker can carry out with those tools. Reply with ONLY a JSON object:\n\
{{\"goal\": \"one sentence\", \"kind\": \"code\" or \"general\", \"steps\": [\"concrete step\", ...], \"skills\": [\"skill names worth loading\"]}}\n\
At most 7 steps. Each step is an action with a checkable result (e.g. \"Run cargo test in ~/proj and confirm it passes\"). \
Include inspection first (read before edit) and verification last (build, test or read back). Pick skills only from the catalog, at most 3.\n\n{}",
        team_brief(tools)
    );
    let user = if context.is_empty() {
        format!("Task: {task}")
    } else {
        format!("Recent conversation:\n{context}\n\nTask: {task}")
    };
    let user = format!("{user}\n\n{}", crate::agent::live_state(""));
    let messages = [
        json!({ "role": "system", "content": system }),
        json!({ "role": "user", "content": user }),
    ];
    match llm.complete(Role::Planner, &messages).await {
        Ok(r) => parse_plan(&r.content, task, code_hint),
        Err(e) => {
            tracing::warn!("planner failed: {e:#}");
            parse_plan("", task, code_hint)
        }
    }
}

fn worker_system(tools: &Tools, plan: &Plan, autopilot: bool) -> String {
    let steps: String = plan
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {s}\n", i + 1))
        .collect();
    let skills = if plan.skills.is_empty() {
        String::new()
    } else {
        format!(
            "Load these skills first (skills view): {}.\n",
            plan.skills.join(", ")
        )
    };
    format!(
        "You are the worker on Darling's team, carrying out a plan on the user's real computer with tools.\n\
GOAL: {goal}\nPLAN:\n{steps}{skills}\n\
Rules:\n\
- Do the work with tools; never just describe it. Follow the plan, adapting when results show a better path.\n\
- Read before you edit. Change files with edit_file (unique match, tolerates whitespace/indent drift) or apply_patch for atomic multi-file edits, or write_file for new files. Keep the project's style.\n\
- Verify everything: re-read edited files, run the build or tests (run_shell with cwd, timeout up to 600), check outputs. Never claim success without ok: true.\n\
- Locate code and files with search_files / find_files, not grep or find in run_shell: they skip .git, node_modules and target folders and return in seconds. Read with read_file (start/lines for big files), not cat or sed. Don't repeat a search you already ran; use web_search or MCP (e.g. context7 for library docs) when you need current facts.\n\
- Shell: non-interactive commands only (-y flags); prefer short focused commands. {approvals}\n\
- If a step is impossible, say exactly why and what the user can do. Never substitute made-up output (invented data, file contents, command results) for a result you couldn't produce.\n\
- Batch independent reads, searches and lookups into one step; only serialize calls when one needs another's result.\n\
- Use tools, not mental arithmetic, for calculations, counts, hashes and dates (run_shell with python3 or date). Keep identifiers, paths and values exactly as given; never quietly \"fix\" one.\n\
- {security} Never send, post or submit anything to other people unless the task gave the exact text.\n\
- If a decision only the user can make blocks you (which account, overwrite or keep), ask_user with short choices, best first; anything else, decide and note your assumption.\n\
- The plan is your checklist, items 1 to {n}: in the same reply as a step's first call, mark it in_progress (checklist, merge: true), and completed once verified; cancel or add items when the plan changes.\n\
- Finish with a plain-text report: what you did, what you verified (with evidence), anything left undone.\n\n{brief}",
        goal = plan.goal,
        n = plan.steps.len(),
        security = crate::agent::SECURITY_RULE,
        approvals = if autopilot {
            "Autopilot is on: reversible actions run without asking; irreversible ones show the user an approval."
        } else {
            "Risky actions show the user an approval sheet; a denial is final."
        },
        brief = team_brief(tools),
    )
}

fn action_log(actions: &[Action]) -> String {
    actions
        .iter()
        .map(|a| {
            format!(
                "- {} {} → {} {}",
                a.name,
                clip(&a.args.to_string(), 200),
                if a.ok { "ok" } else { "FAILED" },
                clip(&a.summary, 160)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

async fn review(llm: &Llm, task: &str, plan: &Plan, report: &str, actions: &[Action]) -> Value {
    let system = format!(
        "You are the reviewer on Darling's team. Judge whether the worker really completed the task, using only the evidence in the action log \
(tool results marked ok/FAILED) and the worker's report. Be strict about claims without evidence, skipped verification and failed steps; \
don't demand extras the task didn't ask for.\n\
Reply with ONLY a JSON object:\n\
{{\"verdict\": \"pass\" or \"fix\", \"issues\": [\"specific problem and how to fix it\"], \
\"spoken\": \"1-3 plain spoken sentences telling the user the outcome (no markdown, no paths unless essential)\", \
\"lesson\": null or {{\"type\": \"memory\", \"text\": \"a lasting fact about the user or their setup\"}} or \
{{\"type\": \"skill\", \"name\": \"kebab-case\", \"description\": \"when to use it\", \"body\": \"markdown steps\"}}}}\n\
Give a lesson only when this run taught something genuinely reusable that isn't obvious. {EMOTION_RULE}"
    );
    let steps: String = plan
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {s}\n", i + 1))
        .collect();
    let user = format!(
        "TASK: {task}\n\nPLAN:\n{steps}\nACTION LOG:\n{}\n\nWORKER REPORT:\n{}",
        clip(&action_log(actions), 20_000),
        clip(report, 6_000)
    );
    let messages = [
        json!({ "role": "system", "content": system }),
        json!({ "role": "user", "content": user }),
    ];
    match llm.complete(Role::Planner, &messages).await {
        Ok(r) => extract_json(&r.content)
            .unwrap_or_else(|| json!({ "verdict": "pass", "spoken": clip(report, 300) })),
        Err(e) => {
            tracing::warn!("reviewer failed: {e:#}");
            // No reviewer available: trust only what the evidence shows.
            let failed = actions.iter().any(|a| !a.ok);
            json!({ "verdict": if failed { "fix" } else { "pass" }, "issues": [], "spoken": clip(report, 300) })
        }
    }
}

/// Runs a task through plan → work → review (→ fix) and returns
/// `{ ok, verdict, spoken, report }` for the quick brain or the user.
pub async fn run(
    llm: &Llm,
    tools: &Arc<Tools>,
    task: &str,
    code_hint: bool,
    history: &[Value],
    turn: u64,
    emit: Emit<'_>,
) -> Value {
    if task.trim().is_empty() {
        return json!({ "ok": false, "error": "task is required" });
    }
    let context = recent_context(history);

    emit(Event::Phase {
        turn,
        phase: "planning".into(),
        model: model_of(llm, Role::Planner),
    });
    emit(Event::Narrate {
        turn,
        text: "Let me plan this out".into(),
    });
    let plan = plan(llm, tools, task, &context, code_hint).await;
    emit(Event::Plan {
        turn,
        goal: plan.goal.clone(),
        steps: plan.steps.clone(),
    });

    let role = if plan.code { Role::Coder } else { Role::Worker };
    emit(Event::Phase {
        turn,
        phase: "working".into(),
        model: model_of(llm, role),
    });
    emit(Event::Narrate {
        turn,
        text: format!("On it. {} steps", plan.steps.len()),
    });
    let autopilot = tools.autopilot();
    let system = worker_system(tools, &plan, autopilot);
    let schemas = tools::team_schemas();
    let live = crate::agent::live_state("");
    // The plan is the worker's checklist (items 1..n), ticked off as it goes; the HUD
    // already shows these steps from the Plan event.
    let list = std::sync::Mutex::new(crate::checklist::Checklist::default());
    let seed: Vec<Value> = plan
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| json!({ "id": (i + 1).to_string(), "content": s, "status": "pending" }))
        .collect();
    let _ = list
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .write(&seed, false);
    let cfg = LoopCfg {
        role,
        system: &system,
        schemas: &schemas,
        max_steps: WORK_STEPS,
        turn,
        stream: false,
        result_limit: 16_000,
        learning: false,
        time_budget: Some(std::time::Duration::from_secs(6 * 60)),
        live: Some(&live),
        checklist: Some(&list),
        // A background agent (agents.rs) runs as turn 0, with nobody watching to answer.
        can_ask: turn > 0,
    };
    let user = if context.is_empty() {
        format!("Task: {task}")
    } else {
        format!("Recent conversation:\n{context}\n\nTask: {task}")
    };
    let mut work = vec![json!({ "role": "user", "content": user })];
    let mut actions = vec![];
    let mut report = match run_loop(llm, tools, &cfg, &mut work, emit).await {
        Ok(o) => {
            actions.extend(o.actions);
            if o.finished {
                o.text
            } else {
                "Ran out of steps before finishing.".into()
            }
        }
        Err(e) => {
            return json!({ "ok": false, "verdict": "error", "error": e, "spoken": "My team couldn't reach a model to do that work just now." });
        }
    };

    emit(Event::Phase {
        turn,
        phase: "reviewing".into(),
        model: model_of(llm, Role::Planner),
    });
    emit(Event::Narrate {
        turn,
        text: "Checking the work".into(),
    });
    let mut verdict = review(llm, task, &plan, &report, &actions).await;

    if verdict["verdict"] == json!("fix") {
        let issues: Vec<String> = verdict["issues"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        emit(Event::Phase {
            turn,
            phase: "fixing".into(),
            model: model_of(llm, role),
        });
        emit(Event::Narrate {
            turn,
            text: "Fixing a few things the review caught".into(),
        });
        let fix = format!(
            "The reviewer found problems:\n{}\nFix them, verify with tools, and give your final report.",
            if issues.is_empty() {
                "- Some steps failed or weren't verified; check the failed tool results above."
                    .into()
            } else {
                issues
                    .iter()
                    .map(|i| format!("- {i}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
        );
        work.push(json!({ "role": "user", "content": fix }));
        let cfg = LoopCfg {
            max_steps: FIX_STEPS,
            ..cfg
        };
        if let Ok(o) = run_loop(llm, tools, &cfg, &mut work, emit).await {
            actions.extend(o.actions);
            if o.finished {
                report = o.text;
            }
            verdict = review(llm, task, &plan, &report, &actions).await;
        }
    }

    // Learning loop: keep one lesson, through the normal (audited, approved) tools.
    if let Some(lesson) = verdict.get("lesson").filter(|l| l.is_object()) {
        let args = match lesson["type"].as_str() {
            Some("memory") => Some((
                "memory",
                json!({ "action": "add", "target": "memory", "text": lesson["text"] }),
            )),
            Some("skill") => Some((
                "skills",
                json!({ "action": "save", "name": lesson["name"], "description": lesson["description"], "body": lesson["body"] }),
            )),
            _ => None,
        };
        if let Some((name, args)) = args {
            let id = format!("learn_{turn}");
            emit(Event::ToolStart {
                turn,
                id: id.clone(),
                name: name.into(),
                args: args.clone(),
            });
            let r = tools.learn_call(name, &args).await;
            emit(Event::ToolEnd {
                turn,
                id,
                name: name.into(),
                ok: r["ok"] == json!(true),
                summary: crate::agent::summarize(&r),
            });
        }
    }

    let passed = verdict["verdict"] == json!("pass");
    let spoken = verdict["spoken"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| clip(&report, 300));
    json!({
        "ok": passed,
        "verdict": if passed { "pass" } else { "needs attention" },
        "spoken": spoken,
        "issues": verdict["issues"],
        "report": clip(&report, 2_500),
        "steps_run": actions.len(),
        "note": "Tell the user the outcome from spoken and report, including anything left undone. Don't delegate this again.",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_json_from_chatter() {
        let v = extract_json(
            "Sure!\n```json\n{\"goal\":\"x {y}\",\"steps\":[\"a\",\"b \\\"q\\\"\"]}\n```",
        )
        .unwrap();
        assert_eq!(v["goal"], "x {y}");
        assert_eq!(v["steps"][1], "b \"q\"");
        assert!(extract_json("no json here").is_none());
    }

    #[test]
    fn plan_falls_back_to_the_task() {
        let p = parse_plan("garbage", "fix the build", false);
        assert_eq!(p.steps, vec!["fix the build"]);
        assert!(!p.code);
        let p = parse_plan(
            r#"{"goal":"g","kind":"code","steps":["1","2"],"skills":["a","b","c","d"]}"#,
            "t",
            false,
        );
        assert!(p.code);
        assert_eq!(p.skills.len(), 3);
    }

    #[test]
    fn context_keeps_recent_turns_in_order() {
        let h: Vec<Value> = (0..12).map(|i| json!({"role": if i % 2 == 0 {"user"} else {"assistant"}, "content": format!("m{i}")})).collect();
        let c = recent_context(&h);
        assert!(c.starts_with("user: m4"));
        assert!(c.ends_with("assistant: m11"));
    }
}

//! Darling's deep team, for jobs too big for the quick voice brain.
//!
//! planner  → reads the task, memory and the skill catalog; writes a structured plan (JSON)
//!            with optional parallel read-only scout tracks and verification checks.
//! scouting → runs up to 3 read-only scout/research tracks concurrently before the worker.
//! worker   → carries the plan out with the full toolset: coding tools, skills, MCP, and
//!            one parallel `dispatch` call. Code jobs run on the coder model.
//! reviewer → inspects the work with read-only tools against the task, action log and
//!            verification criteria; up to 2 bounded fix rounds when issues remain.
//! learning → the reviewer may hand back one lesson: a fact for memory or a reusable
//!            procedure saved as a skill.

use crate::{
    agent::{Action, EMOTION_RULE, Emit, Event, LoopCfg, hostname, run_loop},
    config::Role,
    dispatch,
    llm::Llm,
    tools::{self, Tools},
};
use serde_json::{Value, json};
use std::sync::Arc;

const WORK_STEPS: usize = 40;
const FIX_STEPS: usize = 20;
const REVIEW_STEPS: usize = 6;
const MAX_FIX_ROUNDS: usize = 2;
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

#[derive(Clone, Debug)]
pub struct Plan {
    pub goal: String,
    pub kind: String,
    pub steps: Vec<String>,
    pub verify: Vec<String>,
    pub parallel: Vec<dispatch::Part>,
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
    let verify: Vec<String> = list("verify").into_iter().take(4).collect();
    let parallel: Vec<dispatch::Part> = v["parallel"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let goal = p["goal"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())?;
            // Scout tracks are strictly read-only (`Kind::Plan` includes `web_search`/`read_page`)
            // so parallel prep never collides on disk.
            let kind = dispatch::Kind::Plan;
            Some(dispatch::Part {
                goal: goal.to_string(),
                context: p["context"].as_str().unwrap_or("").trim().to_string(),
                kind,
                timeout_secs: 120,
            })
        })
        .take(3)
        .collect();
    let raw_kind = v["kind"].as_str().unwrap_or("").to_ascii_lowercase();
    let code = code_hint || raw_kind == "code";
    let kind = if code {
        "code".to_string()
    } else if matches!(raw_kind.as_str(), "research" | "automation" | "general") {
        raw_kind
    } else {
        "general".to_string()
    };
    Plan {
        goal: v["goal"]
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| clip(task, 200)),
        kind,
        steps,
        verify,
        parallel,
        skills: list("skills").into_iter().take(3).collect(),
        code,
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
{{\"goal\": \"one sentence\", \"kind\": \"code\"|\"research\"|\"automation\"|\"general\", \"parallel\": [{{\"goal\": \"optional read-only scout/research task\", \"kind\": \"plan\"|\"research\"}}], \"steps\": [\"concrete step\", ...], \"verify\": [\"checkable criterion\", ...], \"skills\": [\"skill names worth loading\"]}}\n\
At most 3 parallel scout items (only when independent lookups genuinely save time), at most 7 steps, at most 4 verify checks. Pick skills only from the catalog, at most 3.\n\n{}",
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

fn worker_system(tools: &Tools, plan: &Plan, scout_brief: &str, autopilot: bool) -> String {
    let steps: String = plan
        .steps
        .iter()
        .enumerate()
        .map(|(i, s)| format!("{}. {s}\n", i + 1))
        .collect();
    let verify = if plan.verify.is_empty() {
        String::new()
    } else {
        format!(
            "VERIFY BEFORE FINISHING:\n{}\n",
            plan.verify
                .iter()
                .map(|v| format!("- {v}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    let skills = if plan.skills.is_empty() {
        String::new()
    } else {
        format!(
            "Load these skills first (skills view): {}.\n",
            plan.skills.join(", ")
        )
    };
    let scouts = if scout_brief.is_empty() {
        String::new()
    } else {
        format!("\nSCOUT FINDINGS (read-only parallel prep):\n{scout_brief}\n")
    };
    format!(
        "You are the {role_name} on Darling's team, carrying out a plan on the user's real computer with tools.\n\
GOAL: {goal}\nPLAN:\n{steps}{verify}{skills}{scouts}\n\
Rules:\n\
- Do the work with tools; never just describe it. Follow the plan, adapting when results show a better path.\n\
- Read before you edit. Change files with edit_file (unique match, tolerates whitespace/indent drift) or apply_patch for atomic multi-file edits, or write_file for new files. Keep the project's style.\n\
- Verify everything: re-read edited files, run the build or tests (run_shell with cwd, timeout up to 600), check outputs. Never claim success without ok: true.\n\
- Locate code and files with search_files / find_files, not grep or find in run_shell. Read with read_file (start/lines for big files). You may call dispatch once if you need up to 6 independent parallel sub-tasks.\n\
- Shell: non-interactive commands only (-y flags); prefer short focused commands. {approvals}\n\
- If a step is impossible, say exactly why and what the user can do. Never substitute made-up output.\n\
- Batch independent reads, searches and lookups into one step.\n\
- {security} Never send, post or submit anything to other people unless the task gave the exact text.\n\
- If a decision only the user can make blocks you, ask_user with short choices, best first; anything else, decide and note your assumption.\n\
- The plan is your checklist, items 1 to {n}: mark items in_progress and completed (checklist, merge: true).\n\
- Finish with a plain-text report: what you did, what you verified (with evidence), anything left undone.\n\n{brief}",
        role_name = if plan.code { "coder" } else { "worker" },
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
                "- {} {} -> {} {}",
                a.name,
                clip(&a.args.to_string(), 200),
                if a.ok { "ok" } else { "FAILED" },
                clip(&a.summary, 160)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

async fn review(
    llm: &Llm,
    tools: &Arc<Tools>,
    task: &str,
    plan: &Plan,
    report: &str,
    actions: &[Action],
    turn: u64,
    emit: Emit<'_>,
) -> Value {
    let system = format!(
        "You are the reviewer on Darling's team. Judge whether the worker really completed the task, using the action log, the worker's report, and (when helpful) your read-only inspection tools to spot-check modified files or verify outputs. \
Be strict about claims without evidence, skipped verification and failed steps; don't demand extras the task didn't ask for.\n\
When ready, reply with ONLY a JSON object:\n\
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
    let verify_block = if plan.verify.is_empty() {
        String::new()
    } else {
        format!(
            "\nVERIFY CRITERIA:\n{}\n",
            plan.verify
                .iter()
                .map(|v| format!("- {v}"))
                .collect::<Vec<_>>()
                .join("\n")
        )
    };
    let user = format!(
        "TASK: {task}\n\nPLAN:\n{steps}{verify_block}\nACTION LOG:\n{}\n\nWORKER REPORT:\n{}",
        clip(&action_log(actions), 20_000),
        clip(report, 6_000)
    );
    let fallback = || {
        let failed = actions.iter().any(|a| !a.ok);
        json!({ "verdict": if failed { "fix" } else { "pass" }, "issues": [], "spoken": clip(report, 300) })
    };
    if actions.is_empty() {
        let messages = [
            json!({ "role": "system", "content": system }),
            json!({ "role": "user", "content": user }),
        ];
        return match llm.complete(Role::Planner, &messages).await {
            Ok(r) => extract_json(&r.content)
                .unwrap_or_else(|| json!({ "verdict": "pass", "spoken": clip(report, 300) })),
            Err(e) => {
                tracing::warn!("reviewer failed: {e:#}");
                fallback()
            }
        };
    }

    // Tool-equipped read-only reviewer pass so claims can be spot-checked against disk.
    let ro_schemas = dispatch::readonly_part_schemas();
    let live = crate::agent::live_state("");
    let cfg = LoopCfg {
        role: Role::Planner,
        system: &system,
        schemas: &ro_schemas,
        max_steps: REVIEW_STEPS,
        turn,
        stream: false,
        result_limit: 8_000,
        learning: false,
        time_budget: Some(std::time::Duration::from_secs(90)),
        live: Some(&live),
        checklist: None,
        can_ask: false,
    };
    let mut work = vec![json!({ "role": "user", "content": user })];
    match Box::pin(run_loop(llm, tools, &cfg, &mut work, emit)).await {
        Ok(o) => extract_json(&o.text)
            .unwrap_or_else(|| json!({ "verdict": "pass", "spoken": clip(report, 300) })),
        Err(e) => {
            tracing::warn!("reviewer loop failed: {e:#}");
            fallback()
        }
    }
}

fn issue_list(verdict: &Value) -> Vec<String> {
    verdict["issues"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// Runs a task through plan -> (scouting) -> work/code -> review (up to 2 fix rounds).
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

    // Optional concurrent read-only scout phase before the worker begins.
    let mut scout_brief = String::new();
    if !plan.parallel.is_empty() {
        emit(Event::Phase {
            turn,
            phase: "scouting".into(),
            model: format!("{} scout track(s)", plan.parallel.len()),
        });
        emit(Event::Narrate {
            turn,
            text: format!("Scouting {} areas in parallel", plan.parallel.len()),
        });
        let scouts = dispatch::run_parts(llm, tools, &plan.parallel, turn, emit).await;
        if let Some(reports) = scouts["reports"].as_array() {
            scout_brief = reports
                .iter()
                .map(|r| {
                    format!(
                        "- [{}] {}: {}",
                        r["kind"].as_str().unwrap_or("plan"),
                        r["goal"].as_str().unwrap_or(""),
                        clip(r["report"].as_str().unwrap_or(""), 1_200)
                    )
                })
                .collect::<Vec<_>>()
                .join("\n");
        }
    }

    let role = if plan.code { Role::Coder } else { Role::Worker };
    let work_phase = if plan.code { "coding" } else { "working" };
    emit(Event::Phase {
        turn,
        phase: work_phase.into(),
        model: model_of(llm, role),
    });
    emit(Event::Narrate {
        turn,
        text: format!("On it. {} steps", plan.steps.len()),
    });
    let autopilot = tools.autopilot();
    let system = worker_system(tools, &plan, &scout_brief, autopilot);
    let schemas = tools::team_schemas();
    let live = crate::agent::live_state("");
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
    let mut verdict = review(llm, tools, task, &plan, &report, &actions, turn, emit).await;

    let mut prev_issue_count: Option<usize> = None;
    for round in 0..MAX_FIX_ROUNDS {
        if verdict["verdict"] != json!("fix") {
            break;
        }
        let issues = issue_list(&verdict);
        if let Some(prev) = prev_issue_count
            && !issues.is_empty()
            && issues.len() >= prev
        {
            break; // no progress between fix rounds
        }
        prev_issue_count = Some(issues.len());

        emit(Event::Phase {
            turn,
            phase: "fixing".into(),
            model: model_of(llm, role),
        });
        emit(Event::Narrate {
            turn,
            text: if round == 0 {
                "Fixing a few things the review caught".into()
            } else {
                "Doing one more verification pass".into()
            },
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
        let fix_cfg = LoopCfg {
            max_steps: FIX_STEPS,
            ..cfg
        };
        let Ok(o) = run_loop(llm, tools, &fix_cfg, &mut work, emit).await else {
            break;
        };
        let ran = o.actions.len();
        actions.extend(o.actions);
        if o.finished {
            report = o.text;
        }
        if ran == 0 {
            break;
        }
        emit(Event::Phase {
            turn,
            phase: "reviewing".into(),
            model: model_of(llm, Role::Planner),
        });
        verdict = review(llm, tools, task, &plan, &report, &actions, turn, emit).await;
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
    fn plan_falls_back_to_the_task_and_parses_parallel_scouts() {
        let p = parse_plan("garbage", "fix the build", false);
        assert_eq!(p.steps, vec!["fix the build"]);
        assert!(!p.code);
        assert!(p.parallel.is_empty());
        let p = parse_plan(
            r#"{"goal":"g","kind":"code","parallel":[{"goal":"Find callers","kind":"plan"},{"goal":"Check docs","kind":"research"},{"goal":"Read tests","kind":"code"}],"steps":["1","2"],"verify":["cargo test passes"],"skills":["a","b","c","d"]}"#,
            "t",
            false,
        );
        assert!(p.code);
        assert_eq!(p.kind, "code");
        assert_eq!(p.skills.len(), 3);
        assert_eq!(p.verify, vec!["cargo test passes"]);
        assert_eq!(p.parallel.len(), 3);
        assert!(p.parallel.iter().all(|t| t.kind.read_only()));
    }

    #[test]
    fn context_keeps_recent_turns_in_order() {
        let h: Vec<Value> = (0..12).map(|i| json!({"role": if i % 2 == 0 {"user"} else {"assistant"}, "content": format!("m{i}")})).collect();
        let c = recent_context(&h);
        assert!(c.starts_with("user: m4"));
        assert!(c.ends_with("assistant: m11"));
    }
}

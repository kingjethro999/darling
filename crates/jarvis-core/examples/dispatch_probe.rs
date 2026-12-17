//! Runs `dispatch` directly with two independent parts against the real providers, to see
//! the sub-agents work side by side. Approvals are denied, so nothing risky runs.
//! `cargo run -p jarvis-core --example dispatch_probe`
use jarvis_core::{
    agent::Event,
    config::Config,
    llm::Llm,
    tools::{BoxFut, Host, Tools},
};
use serde_json::json;
use std::sync::Arc;

struct DenyAll;
impl Host for DenyAll {
    fn confirm(&self, title: String, _d: String) -> BoxFut<bool> {
        println!("  [confirm requested → DENIED] {title}");
        Box::pin(async { false })
    }
    fn set_hud_visible(&self, _v: bool) {}
    fn set_voice(&self, _v: jarvis_core::config::Voice) {}
    fn notice(&self, text: String) {
        println!("  [notice] {text}");
    }
}

#[tokio::main]
async fn main() {
    let cfg = Arc::new(Config::load(Some(std::env::current_dir().unwrap())));
    let llm = Arc::new(Llm::from_config(&cfg));
    let tools = Arc::new(Tools::new(
        cfg.clone(),
        llm.clone(),
        Arc::new(DenyAll),
        Arc::new(jarvis_core::sudo::Sudo::new().unwrap()),
    ));
    let args = json!({ "tasks": [
        { "goal": "Find which lightweight Linux distro is most recommended for a 2015 laptop this year; name two sources.", "kind": "research" },
        { "goal": "List the five largest files directly inside ~/Documents (not subfolders) with their sizes, using list_dir.", "kind": "files" }
    ]});
    let t = std::time::Instant::now();
    let out = jarvis_core::dispatch::run(&llm, &tools, &args, 1, &|e| match e {
        Event::ToolStart { name, args, .. } => {
            let a = args.to_string();
            println!(
                "  [{}ms] → {name} {}",
                t.elapsed().as_millis(),
                &a[..a.len().min(120)]
            )
        }
        Event::ToolEnd { name, ok, .. } => {
            println!("  [{}ms] ← {name} ok={ok}", t.elapsed().as_millis())
        }
        Event::Phase { phase, model, .. } => println!("  == {phase} ({model})"),
        Event::Plan { steps, .. } => println!("  parts:\n    - {}", steps.join("\n    - ")),
        _ => {}
    })
    .await;
    println!(
        "\n{} in {}ms",
        serde_json::to_string_pretty(&out).unwrap(),
        t.elapsed().as_millis()
    );
}

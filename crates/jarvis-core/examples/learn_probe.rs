//! Runs the background learner on a scripted exchange and prints every step.
//! `XDG_DATA_HOME=/tmp/x XDG_CONFIG_HOME=/tmp/x cargo run -p jarvis-core --example learn_probe`
use jarvis_core::{
    agent::Event,
    config::Config,
    learn,
    llm::Llm,
    tools::{BoxFut, Host, Tools},
};
use serde_json::json;
use std::sync::Arc;

struct Quiet;
impl Host for Quiet {
    fn confirm(&self, _t: String, _d: String) -> BoxFut<bool> {
        Box::pin(async { false })
    }
    fn set_hud_visible(&self, _v: bool) {}
    fn start_timer(&self, _s: u64, _l: String) {}
    fn set_voice(&self, _v: jarvis_core::config::Voice) {}
}

#[tokio::main]
async fn main() {
    let cfg = Arc::new(Config::load(Some(std::env::current_dir().unwrap())));
    let llm = Arc::new(Llm::new(cfg.providers.clone()).with_team(cfg.team.clone()));
    let tools = Arc::new(Tools::new(
        cfg.clone(),
        llm.clone(),
        Arc::new(Quiet),
        Arc::new(jarvis_core::sudo::Sudo::new().unwrap()),
    ));
    let user = std::env::args().nth(1).unwrap_or_else(|| {
        "List what's in my Desktop folder. And you keep reading full paths out loud when you list folders; stop doing that, just say the names.".into()
    });
    let exchange = vec![
        json!({"role":"user","content": user}),
        json!({"role":"assistant","content":"","tool_calls":[{"id":"c1","type":"function","function":{"name":"list_dir","arguments":"{\"path\":\"~/Desktop\"}"}}]}),
        json!({"role":"tool","tool_call_id":"c1","content":"{\"ok\":true,\"count\":3,\"items\":[{\"name\":\"jarvis\"},{\"name\":\"zelthia\"},{\"name\":\"notes.md\"}]}"}),
        json!({"role":"assistant","content":"jarvis, zelthia and notes.md."}),
    ];
    let emit = |e: Event| match e {
        Event::ToolStart { name, args, .. } => println!("→ {name} {args}"),
        Event::ToolEnd {
            name, ok, summary, ..
        } => println!("← {name} ok={ok} {summary}"),
        _ => {}
    };
    match learn::review_with(&llm, &tools, &exchange, &emit).await {
        Ok(out) => {
            println!("\nlearner said: {}", out.text);
            println!("announce: {:?}", learn::learned_line(&out));
        }
        Err(e) => println!("\nERROR {e}"),
    }
}

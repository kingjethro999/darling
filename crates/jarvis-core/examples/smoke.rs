//! Live end-to-end check against the real desktop and AI providers.
//! `cargo run -p jarvis-core --example smoke -- "question"`
use jarvis_core::{
    agent::{Agent, Event},
    config::Config,
    llm::Llm,
    tools::{BoxFut, Host, Tools},
};
use std::sync::Arc;

struct DenyAll;
impl Host for DenyAll {
    fn confirm(&self, title: String, _d: String) -> BoxFut<bool> {
        println!("  [confirm requested → DENIED] {title}");
        Box::pin(async { false })
    }
    fn set_hud_visible(&self, _v: bool) {}
    fn start_timer(&self, s: u64, l: String) {
        println!("  [timer {s}s: {l}]");
    }
    fn set_voice(&self, v: jarvis_core::config::Voice) {
        println!("  [voice {v:?}]");
    }
}

#[tokio::main]
async fn main() {
    let cfg = Arc::new(Config::load(Some(std::env::current_dir().unwrap())));
    println!(
        "providers: {:?}",
        cfg.providers
            .iter()
            .map(|p| format!("{}:{}", p.name, p.model))
            .collect::<Vec<_>>()
    );
    let llm = Arc::new(Llm::new(cfg.providers.clone()));
    let tools = Arc::new(Tools {
        cfg: cfg.clone(),
        llm: llm.clone(),
        host: Arc::new(DenyAll),
        sudo: Arc::new(jarvis_core::sudo::Sudo::new().unwrap()),
    });
    let mut agent = Agent::new(llm, tools);
    let q = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "What's my battery and RAM usage?".into());
    let t = std::time::Instant::now();
    let first = std::sync::Mutex::new(None::<u128>);
    agent
        .ask(&q, &|e| match e {
            Event::Token { text, .. } => {
                first.lock().unwrap().get_or_insert(t.elapsed().as_millis());
                print!("{text}");
            }
            Event::ToolStart { name, args, .. } => {
                println!("  [{}ms] → {name} {args}", t.elapsed().as_millis())
            }
            Event::ToolEnd {
                name, ok, summary, ..
            } => println!(
                "  [{}ms] ← {name} ok={ok} {summary}",
                t.elapsed().as_millis()
            ),
            Event::Done { provider, .. } => println!(
                "\n[done via {provider} in {}ms, first token {:?}ms]",
                t.elapsed().as_millis(),
                first.lock().unwrap()
            ),
            Event::Error { message, .. } => println!("\nERROR {message}"),
            _ => {}
        })
        .await;
}

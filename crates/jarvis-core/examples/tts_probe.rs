//! Live check of each voice engine: `cargo run -p jarvis-core --example tts_probe -- edge|gemini|chain`.
use jarvis_core::{
    config::{Config, Voice},
    tts,
};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[tokio::main]
async fn main() {
    let which = std::env::args().nth(1).unwrap_or_else(|| "edge".into());
    let out = std::env::args()
        .nth(2)
        .unwrap_or_else(|| "/tmp/darling-probe".into());
    let cfg = Config::load(Some(std::env::current_dir().unwrap()));
    let text = "Good evening. [laugh] All systems are online.";
    let t = Instant::now();
    match which.as_str() {
        "edge" => {
            for v in [Voice::Female, Voice::Male, Voice::Friendly] {
                let t = Instant::now();
                match tts::edge::synthesize(
                    &tts::for_engine(text, tts::Engine::Edge),
                    tts::edge_voice(v),
                    Duration::from_secs(12),
                )
                .await
                {
                    Ok(b) => {
                        std::fs::write(format!("{out}-edge-{v:?}.mp3"), &b).unwrap();
                        println!(
                            "edge {v:?}: {} bytes in {} ms",
                            b.len(),
                            t.elapsed().as_millis()
                        );
                    }
                    Err(e) => println!("edge {v:?}: ERROR {e:#}"),
                }
            }
        }
        _ => {
            let http = reqwest::Client::new();
            let only_gemini = which == "gemini";
            let engine = tts::Tts::new(
                http,
                if only_gemini {
                    None
                } else {
                    cfg.openrouter_key.clone()
                },
                cfg.tts_model.clone(),
                cfg.gemini_key.clone(),
                cfg.gemini_tts_model.clone(),
                tts::find_piper(&cfg.data_dir),
                Arc::new(|m| println!("NOTICE: {m}")),
            );
            println!("engines: {:?}", engine.engines());
            match engine.synthesize(text, Voice::Female).await {
                Some(a) => {
                    std::fs::write(format!("{out}-chain.audio"), &a.bytes).unwrap();
                    println!(
                        "chain: {:?} {} bytes in {} ms",
                        a.engine,
                        a.bytes.len(),
                        t.elapsed().as_millis()
                    );
                }
                None => println!("chain: every engine failed"),
            }
        }
    }
}

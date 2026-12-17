// Prevents an extra console window on Windows release builds; harmless on Linux.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // `--wake-probe <dir>`: load the wake-word models and score a second of silence, then
    // exit. Run as a child first, so a CPU that can't run them crashes the child, not Darling.
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("--wake-probe") {
        std::process::exit(jarvis_app::wake_probe(args.get(2).map(String::as_str)));
    }
    // `--import-keys`: the installers' look for API keys already on this computer.
    if args.get(1).map(String::as_str) == Some("--import-keys") {
        std::process::exit(jarvis_app::import_keys_cli(&args[2..]));
    }
    jarvis_app::run()
}

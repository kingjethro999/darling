fn main() {
    link_macos_clang_rt();
    tauri_build::build()
}

/// ONNX Runtime's prebuilt macOS CoreML objects call `___isPlatformVersionAtLeast`,
/// which LTO release builds can drop from Rust's implicit compiler-rt linkage
/// (rust-lang/rust#138944 / #164915). Link `clang_rt.osx` explicitly on macOS.
fn link_macos_clang_rt() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    println!("cargo:rerun-if-env-changed=CC");
    let cc = std::env::var("CC").unwrap_or_else(|_| "clang".to_string());
    let mut candidates = Vec::new();
    if let Ok(out) = std::process::Command::new(&cc)
        .arg("--print-resource-dir")
        .output()
    {
        if out.status.success() {
            let dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !dir.is_empty() {
                candidates.push(std::path::PathBuf::from(dir).join("lib/darwin"));
            }
        }
    }
    if let Ok(out) = std::process::Command::new(&cc)
        .arg("--print-search-dirs")
        .output()
    {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            if let Some(list) = stdout.lines().find_map(|l| l.strip_prefix("libraries: =")) {
                for entry in list.split(':').map(str::trim).filter(|s| !s.is_empty()) {
                    candidates.push(std::path::PathBuf::from(entry).join("lib/darwin"));
                }
            }
        }
    }
    if let Some(dir) = candidates
        .iter()
        .find(|d| d.join("libclang_rt.osx.a").is_file())
        .or_else(|| candidates.first())
    {
        println!("cargo:rustc-link-search=native={}", dir.display());
        println!("cargo:rustc-link-lib=clang_rt.osx");
    }
}

//! Runs RustScript sources as the `src/main.rsx` of an app that depends on
//! this leaf, through `rsc`: the one in `RSC`, else the one `cargo build`
//! left in the repository's `target/`.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use rsc_leaf_sdk::serde_json::{self, Value};

/// An error `rsc check` reports.
#[derive(Debug)]
pub struct Diagnostic {
    pub message: String,
    pub help: Option<String>,
}

fn rsc() -> PathBuf {
    if let Some(path) = std::env::var_os("RSC") {
        return PathBuf::from(path);
    }
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    ["release", "debug"]
        .iter()
        .map(|profile| repository.join("target").join(profile).join("rsc"))
        .find(|path| path.is_file())
        .expect("no `rsc`: run `cargo build --bin rsc` at the repository root or set `RSC`")
}

/// A fresh app with `source` as its `src/main.rsx`, removed when dropped.
struct App(PathBuf);

impl App {
    fn new(source: &str) -> App {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "app_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(dir.join("src")).expect("the app folder is made");
        let leaf = Path::new(env!("CARGO_MANIFEST_DIR"));
        std::fs::write(
            dir.join("rsc.toml"),
            format!(
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\ncrypto_pki = {{ path = {:?} }}\n",
                leaf.display().to_string()
            ),
        )
        .expect("rsc.toml is written");
        std::fs::write(dir.join("src/main.rsx"), source).expect("main.rsx is written");
        App(dir)
    }

    fn rsc(&self, command: &str, flags: &[&str]) -> Output {
        Command::new(rsc())
            .arg(command)
            .args(flags)
            .arg(&self.0)
            .output()
            .expect("`rsc` runs")
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn errors_of(app: &App) -> Vec<Diagnostic> {
    let output = app.rsc("check", &["--json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
        panic!(
            "`rsc check --json` printed no JSON ({e}): {}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    });
    report["diagnostics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|diagnostic| diagnostic["severity"] == "error")
        .map(|diagnostic| Diagnostic {
            message: diagnostic["message"]
                .as_str()
                .unwrap_or_default()
                .to_string(),
            help: diagnostic["help"].as_str().map(str::to_string),
        })
        .collect()
}

/// The errors of `source`.
pub fn check_source(source: &str) -> Vec<Diagnostic> {
    errors_of(&App::new(source))
}

/// What `main` printed, lines joined with `\n`; `Err` with the runtime
/// error (`main() returned Err(...)` for an `Err` it returned), or the
/// first compile error.
pub fn run_source(source: &str) -> Result<String, String> {
    let app = App::new(source);
    let errors = errors_of(&app);
    if let Some(error) = errors.into_iter().next() {
        return Err(error.message);
    }
    let output = app.rsc("run", &[]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if let Some(at) = stderr.find("runtime error: ") {
        let error = &stderr[at + "runtime error: ".len()..];
        return Err(error.lines().next().unwrap_or_default().to_string());
    }
    if !output.status.success() {
        return Err(stderr.into_owned());
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(stdout.strip_suffix('\n').unwrap_or(&stdout).to_string())
}

/// `Ok` when every `test` block of `source` passes, else what `rsc test`
/// printed.
pub fn run_test_source(source: &str) -> Result<(), String> {
    let output = App::new(source).rsc("test", &[]);
    if output.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

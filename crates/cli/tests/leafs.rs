//! A project that depends on a native leaf with plain functions, a module and
//! two capabilities works through `rsc run`, `rsc test` and a binary built by
//! `rsc build`.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::Once,
    thread,
    time::{Duration, Instant},
};

/// The first command builds the library of the leaf with `cargo`.
const LIMIT: Duration = Duration::from_secs(600);

const SHOP_OUTPUT: &str = "[pen] left 6 printed 1 gross 119; only 6 of `pen` left; 6";

/// The project `shop_app` of the conformance crate, which depends on
/// `shop_leaf`. The library of the leaf is built by the first test that asks,
/// so that the tests, which run side by side, do not build it at once.
fn shop_app() -> PathBuf {
    static BUILT: Once = Once::new();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformance/leaf_projects/shop_app");
    BUILT.call_once(|| {
        output_of(rsc(&["run", app.to_str().unwrap()], &std::env::temp_dir()));
    });
    app
}

/// An empty directory for what a command writes.
struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rsc_leafs_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Ends the process when the test is over, however it ends.
struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn rsc(args: &[&str], dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rsc"));
    command.args(args).current_dir(dir);
    command
}

fn output_of(mut command: Command) -> String {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut running = Running(command.spawn().unwrap());
    let started = Instant::now();
    while running.0.try_wait().unwrap().is_none() {
        assert!(
            started.elapsed() < LIMIT,
            "the command did not end within {LIMIT:?}"
        );
        thread::sleep(Duration::from_millis(20));
    }
    let mut printed = String::new();
    running
        .0
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut printed)
        .unwrap();
    running
        .0
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut printed)
        .unwrap();
    printed
}

#[test]
fn rsc_run_calls_the_functions_and_capabilities_of_a_leaf() {
    let scratch = Scratch::new("run");
    let app = shop_app();

    let printed = output_of(rsc(&["run", app.to_str().unwrap()], &scratch.0));

    assert_eq!(printed.trim(), SHOP_OUTPUT);
}

#[test]
fn rsc_test_mocks_the_capabilities_of_a_leaf() {
    let scratch = Scratch::new("test");
    let app = shop_app();

    let printed = output_of(rsc(&["test", app.to_str().unwrap()], &scratch.0));

    assert!(
        printed.contains("PASS  the capabilities of two modules of a leaf are replaced one by one")
            && printed.contains("1 passed; 0 failed"),
        "{printed}"
    );
}

#[test]
fn binary_built_by_rsc_build_carries_every_contract_of_a_leaf() {
    let scratch = Scratch::new("build");
    let app = shop_app();
    let binary = scratch.0.join("shop-bin");

    let built = output_of(rsc(
        &[
            "build",
            app.to_str().unwrap(),
            "-o",
            binary.to_str().unwrap(),
        ],
        &scratch.0,
    ));
    // The binary unpacks itself below the home directory.
    let mut run = Command::new(&binary);
    run.current_dir(&scratch.0).env("HOME", &scratch.0);
    let printed = if binary.is_file() {
        output_of(run)
    } else {
        String::new()
    };

    assert_eq!(printed.trim(), SHOP_OUTPUT, "build said: {built}");
}

#[test]
fn rsc_symbols_lists_what_a_leaf_declares_with_its_module() {
    let scratch = Scratch::new("symbols");
    let app = shop_app();

    let printed = output_of(rsc(&["symbols", app.to_str().unwrap()], &scratch.0));
    let symbols: serde_json::Value = serde_json::from_str(&printed).unwrap();
    let module_of = |name: &str| {
        symbols["symbols"]
            .as_array()
            .unwrap()
            .iter()
            .find(|symbol| symbol["name"] == name)
            .map(|symbol| symbol["module"].as_str().unwrap_or("").to_string())
    };

    assert_eq!(
        (
            module_of("gross"),
            module_of("Stock"),
            module_of("label"),
            module_of("Printer")
        ),
        (
            Some("shop_leaf".to_string()),
            Some("shop_leaf".to_string()),
            Some("shop_leaf/labels".to_string()),
            Some("shop_leaf/labels".to_string())
        )
    );
}

/// Copies `from` to `to`, leaving out what `cargo` built.
fn copy_without_target(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (source, copy) = (entry.path(), to.join(entry.file_name()));
        if entry.file_name() == "target" {
            continue;
        }
        if source.is_dir() {
            copy_without_target(&source, &copy);
        } else {
            fs::copy(&source, &copy).unwrap();
        }
    }
}

#[test]
fn rsc_run_finds_a_leaf_that_cargo_built_into_the_cargo_target_dir() {
    let scratch = Scratch::new("target_dir");
    let projects = Path::new(env!("CARGO_MANIFEST_DIR")).join("../conformance/leaf_projects");
    copy_without_target(&projects.join("shop_leaf"), &scratch.0.join("shop_leaf"));
    copy_without_target(&projects.join("shop_app"), &scratch.0.join("shop_app"));
    let leaf_manifest = scratch.0.join("shop_leaf/Cargo.toml");
    let sdk = Path::new(env!("CARGO_MANIFEST_DIR")).join("../leaf-sdk");
    let manifest = fs::read_to_string(&leaf_manifest).unwrap().replace(
        "../../../leaf-sdk",
        sdk.canonicalize().unwrap().to_str().unwrap(),
    );
    fs::write(&leaf_manifest, manifest).unwrap();
    let target_dir = scratch.0.join("cargo-target");
    let mut run = rsc(
        &["run", scratch.0.join("shop_app").to_str().unwrap()],
        &scratch.0,
    );
    run.env("CARGO_TARGET_DIR", &target_dir);

    let printed = output_of(run);

    assert_eq!(
        (printed.trim(), scratch.0.join("shop_leaf/target").exists()),
        (SHOP_OUTPUT, false)
    );
}

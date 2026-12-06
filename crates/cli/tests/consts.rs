//! `rsc symbols` lists a `const` and `rsc fmt` writes it in one shape.

use std::{fs, path::PathBuf, process::Command};

fn scratch_file(name: &str, source: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rsc_consts_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.rsx");
    fs::write(&file, source).unwrap();
    file
}

fn run(args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_rsc"))
        .args(args)
        .output()
        .unwrap();
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn rsc_symbols_lists_a_const_with_its_type() {
    let file = scratch_file("symbols", "pub const MAX: Int = 10\nfn main() {}\n");

    let printed = run(&["symbols", file.to_str().unwrap()]);
    let symbols: serde_json::Value = serde_json::from_str(&printed).unwrap();
    let entry = symbols["symbols"]
        .as_array()
        .unwrap()
        .iter()
        .find(|symbol| symbol["name"] == "MAX")
        .cloned()
        .unwrap();

    assert_eq!(
        (entry["kind"].as_str(), entry["detail"].as_str()),
        (Some("const"), Some("pub const MAX: Int"))
    );
}

#[test]
fn rsc_fmt_keeps_consts_together_and_spaces_them_from_functions() {
    let file = scratch_file(
        "fmt",
        "const A:Int=1\n\n\nconst B : List<Int> = [1,2]\nfn main() {}\n",
    );

    run(&["fmt", file.to_str().unwrap()]);

    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "const A: Int = 1\nconst B: List<Int> = [1, 2]\n\nfn main() {}\n"
    );
}

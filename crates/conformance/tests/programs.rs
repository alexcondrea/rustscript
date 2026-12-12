//! Every program under `programs/` runs through lexer, parser, type checker
//! and VM like `rsc run` would. Its first line states what must come out:
//! `// expect: <printed output>` or `// expect error: <first diagnostic or
//! runtime error>`, or `// expect tests: <printed output>` for a program
//! whose `test` blocks are run instead of `main`.

use std::{fs, path::Path};

use rsc_conformance::{run_source, run_test_source};

fn expectation(source: &str) -> Result<String, String> {
    let first_line = source.lines().next().unwrap_or_default();
    if let Some(output) = first_line.strip_prefix("// expect tests: ") {
        Ok(output.to_string())
    } else if let Some(error) = first_line.strip_prefix("// expect error: ") {
        Err(error.to_string())
    } else if let Some(output) = first_line.strip_prefix("// expect: ") {
        Ok(output.to_string())
    } else {
        panic!(
            "the first line must be `// expect: ...` or `// expect error: ...`, found {first_line:?}"
        )
    }
}

#[test]
fn every_program_produces_its_expected_output() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("programs");
    let mut paths: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "rsx"))
        .collect();
    paths.sort();

    let mismatches: Vec<String> = paths
        .iter()
        .filter_map(|path| {
            let source = fs::read_to_string(path).unwrap();
            let expected = expectation(&source);
            let actual = if source.starts_with("// expect tests: ") {
                run_test_source(&source)
            } else {
                run_source(&source)
            };
            (actual != expected).then(|| {
                format!(
                    "{}\n    expected {expected:?}\n    actual   {actual:?}",
                    path.file_name().unwrap().to_string_lossy()
                )
            })
        })
        .collect();

    assert!(paths.len() >= 50, "found only {} programs", paths.len());
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

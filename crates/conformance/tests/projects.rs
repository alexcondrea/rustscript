//! Every project under `projects/` is checked and run like `rsc run` would,
//! and its tests are run like `rsc test` would. The first line of its
//! `app/src/main.rsx` states what must come out: `// expect: <printed
//! output>` or `// expect error: <first diagnostic or runtime error>`. A
//! second line `// tests: <count>` states how many tests the project has;
//! every test of a project must pass.

use std::{fs, path::Path};

use rsc_conformance::ProjectFixture;

fn expectation(main_source: &str) -> (Result<String, String>, usize) {
    let mut lines = main_source.lines();
    let first_line = lines.next().unwrap_or_default();
    let output = if let Some(error) = first_line.strip_prefix("// expect error: ") {
        Err(error.to_string())
    } else if let Some(output) = first_line.strip_prefix("// expect: ") {
        Ok(output.to_string())
    } else {
        panic!(
            "the first line must be `// expect: ...` or `// expect error: ...`, found {first_line:?}"
        )
    };
    let tests = lines
        .next()
        .and_then(|line| line.strip_prefix("// tests: "))
        .map(|count| count.parse().expect("`// tests:` takes a number"))
        .unwrap_or(0);
    (output, tests)
}

fn mismatch(directory: &Path) -> Option<String> {
    let name = directory.file_name().unwrap().to_string_lossy().to_string();
    let main_source = fs::read_to_string(directory.join("app/src/main.rsx")).unwrap();
    let (expected, expected_tests) = expectation(&main_source);
    let project = ProjectFixture::copy_of(directory);

    let actual = project.run();
    if actual != expected {
        return Some(format!(
            "{name}\n    expected {expected:?}\n    actual   {actual:?}"
        ));
    }
    if expected.is_err() && expected_tests == 0 {
        return None;
    }
    let outcomes = match project.run_tests() {
        Ok(outcomes) => outcomes,
        Err(error) => return Some(format!("{name}\n    tests did not run: {error}")),
    };
    let failed: Vec<String> = outcomes
        .iter()
        .filter_map(|(test, error)| Some(format!("{test}: {}", error.as_ref()?)))
        .collect();
    if !failed.is_empty() || outcomes.len() != expected_tests {
        return Some(format!(
            "{name}\n    expected {expected_tests} passing tests, found {} with failures {failed:?}",
            outcomes.len()
        ));
    }
    None
}

#[test]
fn every_project_produces_its_expected_output() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("projects");
    let mut projects: Vec<_> = fs::read_dir(&directory)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .collect();
    projects.sort();

    let mismatches: Vec<String> = projects.iter().filter_map(|path| mismatch(path)).collect();

    assert!(
        projects.len() >= 16,
        "found only {} projects",
        projects.len()
    );
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

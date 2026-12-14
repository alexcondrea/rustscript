//! Every RustScript snippet in the documentation checks the way its fence
//! says: a plain `rust` block checks clean, `rust,compile_fail` is rejected
//! (with the text of a following `<!-- error: ... -->` comment in one of its
//! errors), `rust,ignore` is skipped and must be explained by a comment right
//! above it. `rust,continues` checks the snippet after the one before it in
//! the same file, for a page that builds one program from its snippets.
//! Lines starting with `# ` are compiled but hidden by mdBook.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use rsc_conformance::check_source;
use rsc_diagnostics::Severity;

struct Snippet {
    location: String,
    mode: Mode,
    source: String,
    expected_error: Option<String>,
    explained: bool,
}

#[derive(PartialEq)]
enum Mode {
    Clean,
    CompileFail,
    Ignore,
}

fn markdown_files(root: &Path, files: &mut Vec<PathBuf>) {
    let mut entries: Vec<_> = fs::read_dir(root)
        .expect("readable directory")
        .map(|entry| entry.expect("directory entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            markdown_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "md") {
            files.push(path);
        }
    }
}

fn snippets_of(path: &Path, relative: &str) -> Vec<Snippet> {
    let text = fs::read_to_string(path).expect("readable markdown file");
    let lines: Vec<&str> = text.lines().collect();
    let mut snippets = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let trimmed = lines[index].trim_start();
        let Some(info) = trimmed.strip_prefix("```") else {
            index += 1;
            continue;
        };
        let start = index;
        let mut body = Vec::new();
        index += 1;
        while index < lines.len() && !lines[index].trim_start().starts_with("```") {
            body.push(lines[index]);
            index += 1;
        }
        index += 1;
        let mut tags = info.split(',').map(str::trim);
        if tags.next() != Some("rust") {
            continue;
        }
        let mut mode = Mode::Clean;
        let mut continues = false;
        for tag in tags {
            match tag {
                "compile_fail" => mode = Mode::CompileFail,
                "ignore" => mode = Mode::Ignore,
                "continues" => continues = true,
                other => panic!(
                    "{relative}:{}: unknown fence attribute `{other}`",
                    start + 1
                ),
            }
        }
        let indent = lines[start].len() - trimmed.len();
        let mut source = body
            .iter()
            .map(|line| {
                let line = line.get(indent..).unwrap_or("");
                match line.strip_prefix("# ") {
                    Some(hidden) => hidden,
                    None if line == "#" => "",
                    None => line,
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        if continues {
            let previous = snippets
                .last()
                .map(|snippet: &Snippet| snippet.source.as_str());
            source = format!("{}\n{source}", previous.unwrap_or_default());
        }
        let after = lines.get(index).map(|line| line.trim()).unwrap_or("");
        let expected_error = after
            .strip_prefix("<!-- error:")
            .and_then(|rest| rest.strip_suffix("-->"))
            .map(|message| message.trim().to_string());
        let explained = start > 0
            && lines[start - 1].trim_start().starts_with("<!-- ignore:")
            && lines[start - 1].trim_end().ends_with("-->");
        snippets.push(Snippet {
            location: format!("{relative}:{}", start + 1),
            mode,
            source,
            expected_error,
            explained,
        });
    }
    snippets
}

fn all_snippets() -> Vec<Snippet> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    markdown_files(&root.join("docs/src"), &mut files);
    for name in ["README.md", "SPEC.md", "benchmarks/ROSETTA_STONE.md"] {
        files.push(root.join(name));
    }
    files
        .iter()
        .flat_map(|path| {
            let relative = path.strip_prefix(&root).unwrap().display().to_string();
            snippets_of(path, &relative)
        })
        .collect()
}

fn failure_of(snippet: &Snippet) -> Option<String> {
    let errors: Vec<_> = check_source(&snippet.source)
        .into_iter()
        .filter(|diagnostic| diagnostic.severity == Severity::Error)
        .collect();
    let location = &snippet.location;
    match snippet.mode {
        Mode::Ignore => (!snippet.explained).then(|| {
            format!(
                "{location}: `rust,ignore` needs a `<!-- ignore: reason -->` line right above it"
            )
        }),
        Mode::Clean => (!errors.is_empty()).then(|| {
            let messages: Vec<_> = errors
                .iter()
                .map(|diagnostic| {
                    format!(
                        "{} (help: {})",
                        diagnostic.message,
                        diagnostic.help.as_deref().unwrap_or("none")
                    )
                })
                .collect();
            format!("{location}: {}", messages.join("; "))
        }),
        Mode::CompileFail if errors.is_empty() => {
            Some(format!("{location}: compile_fail snippet checks clean"))
        }
        Mode::CompileFail => {
            let expected = snippet.expected_error.as_ref()?;
            (!errors
                .iter()
                .any(|diagnostic| diagnostic.message.contains(expected)))
            .then(|| {
                let found: Vec<_> = errors.iter().map(|d| d.message.as_str()).collect();
                format!(
                    "{location}: no error contains `{expected}`, got: {}",
                    found.join("; ")
                )
            })
        }
    }
}

#[test]
fn every_documented_snippet_checks_as_its_fence_says() {
    let failures: Vec<String> = all_snippets().iter().filter_map(failure_of).collect();
    assert!(failures.is_empty(), "\n{}\n", failures.join("\n"));
}

fn snippets_of_text(text: &str) -> Vec<Snippet> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
        "rsc_docs_snippets_{}_{}.md",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ));
    fs::write(&path, text).expect("writable temp file");
    let snippets = snippets_of(&path, "probe.md");
    let _ = fs::remove_file(&path);
    snippets
}

#[test]
fn a_compile_fail_snippet_that_checks_clean_is_reported() {
    let snippets = snippets_of_text("```rust,compile_fail\nfn main() {}\n```\n");
    assert!(failure_of(&snippets[0]).is_some());
}

#[test]
fn a_compile_fail_snippet_is_matched_against_its_error_comment() {
    let snippets = snippets_of_text(
        "```rust,compile_fail\nfn main() { while true { } }\n```\n<!-- error: no such text -->\n",
    );
    assert!(failure_of(&snippets[0]).is_some_and(|message| message.contains("no such text")));
}

#[test]
fn a_hidden_line_is_compiled() {
    let snippets = snippets_of_text("```rust\n# fn main() {\nlet _ = 1\n# }\n```\n");
    assert!(failure_of(&snippets[0]).is_none());
}

#[test]
fn an_ignored_snippet_needs_a_reason() {
    let snippets = snippets_of_text("```rust,ignore\nnot code\n```\n");
    assert!(failure_of(&snippets[0]).is_some());
}

#[test]
fn the_documentation_has_snippets_to_check() {
    assert!(all_snippets().len() > 70);
}

//! Texts: building one piece by piece, and what `std/text` and the number
//! types offer to search, cut, pad, classify, quote and format them.

use std::time::{Duration, Instant};

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!("use std/text\n\nfn main() {{\n{body}\n}}\n")).unwrap_or_else(|error| error)
}

#[test]
fn appending_to_a_text_in_a_loop_takes_time_in_proportion_to_its_length() {
    let started = Instant::now();

    let output = printed(
        "    var s = \"\"\n    for _ in 0..300000 {\n        s = \"${s}ab\"\n    }\n    println(\"${s.len()}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("600000", true)
    );
}

#[test]
fn appending_to_a_text_leaves_a_copy_taken_before_unchanged() {
    assert_eq!(
        printed(
            "    var s = \"a\"\n    let kept = s\n    s = \"${s}${s}b\"\n    s = \"${s}!\"\n    println(\"${kept} ${s}\")"
        ),
        "a aab!"
    );
}

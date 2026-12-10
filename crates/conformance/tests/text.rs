//! Texts: building one piece by piece, and what `std/text` and the number
//! types offer to search, cut, pad, classify, quote and format them.

use std::time::{Duration, Instant};

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> String {
    run_source(&format!("use std/text\n\nfn main() {{\n{body}\n}}\n")).unwrap_or_else(|error| error)
}

#[test]
fn appending_to_a_text_in_a_loop_takes_time_in_proportion_to_its_length() {
    let started = Instant::now();

    let output = printed(
        "    var s = \"\"\n    for _ in 0..1000000 {\n        s = \"${s}ab\"\n    }\n    println(\"${s.len()}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("2000000", true)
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

#[test]
fn a_part_that_changes_the_text_sees_the_text_as_it_was() {
    assert_eq!(
        printed(
            "    var s = \"x\"\n    let change = true\n    s = \"${s}${if change {\n        s = \"q\"\n        \"a\"\n    } else {\n        \"b\"\n    }}\"\n    println(s)"
        ),
        "xa"
    );
}

fn first_error(source: &str) -> (String, String) {
    let errors = check_source(source);
    let error = errors.first().expect("an error");
    (
        error.message.clone(),
        error.help.clone().unwrap_or_default(),
    )
}

fn in_main(body: &str) -> String {
    format!("use std/text\n\nfn main() {{\n{body}\n}}\n")
}

#[test]
fn positions_count_characters() {
    assert_eq!(
        printed(
            "    let s = \"héllo wörld\"\n    println(\"${s.index_of(\"wö\")} ${s.last_index_of(\"l\")} ${s.index_of(\"zz\")} ${s.count(\"l\")}\")"
        ),
        "Some(6) Some(9) None 3"
    );
}

#[test]
fn slice_takes_characters_and_stops_at_the_end() {
    assert_eq!(
        printed(
            "    let s = \"héllo\"\n    println(\"[${s.slice(1, 3)}] [${s.slice(2)}] [${s.slice(3, 99)}] [${s.slice(9)}]\")"
        ),
        "[él] [llo] [lo] []"
    );
}

#[test]
fn slice_that_ends_before_it_starts_is_an_error() {
    assert_eq!(
        first_error(&in_main("    println(\"abc\".slice(2, 1))")),
        (
            "`slice` requires `end >= start`".to_string(),
            "the end of a slice comes at or after its start".to_string()
        )
    );
}

#[test]
fn slice_with_a_start_only_known_when_it_runs_is_checked_then() {
    assert_eq!(
        run_source(&in_main(
            "    let start = Int.parse(\"-1\") ?? 0\n    println(\"abc\".slice(start, 2))"
        )),
        Err("`slice` requires `start >= 0`: positions count characters from 0".to_string())
    );
}

#[test]
fn repeat_and_pad_build_texts_of_a_width() {
    assert_eq!(
        printed(
            "    println(\"[${\"ab\".repeat(3)}] [${\"7\".pad_start(3, \"0\")}] [${\"ab\".pad_end(4)}] [${\"abcdef\".pad_start(2)}] [${\"é\".pad_end(3, \"é\")}]\")"
        ),
        "[ababab] [007] [ab  ] [abcdef] [ééé]"
    );
}

#[test]
fn padding_with_more_than_one_character_is_an_error() {
    assert_eq!(
        first_error(&in_main("    println(\"7\".pad_start(3, \"ab\"))")).0,
        "`pad_start` requires `fill.len() == 1`"
    );
}

#[test]
fn repeat_a_negative_number_of_times_is_an_error() {
    assert_eq!(
        first_error(&in_main("    println(\"ab\".repeat(-1))")).0,
        "`repeat` requires `count >= 0`"
    );
}

#[test]
fn trim_removes_white_space_or_the_characters_given() {
    assert_eq!(
        printed(
            "    println(\"[${\" \\tx\\u{3000}\".trim()}] [${\"--x-+\".trim(\"-+\")}] [${\"--x--\".trim_start(\"-\")}] [${\"  x  \".trim_end()}] [${\"file.txt\".trim_suffix(\".txt\")}] [${\"file.txt\".trim_prefix(\"x\")}]\")"
        ),
        "[x] [x] [x--] [  x] [file] [file.txt]"
    );
}

#[test]
fn split_takes_a_limit_and_split_once_cuts_at_the_first_separator() {
    assert_eq!(
        printed(
            "    println(\"${\"a,b,c\".split(\",\", 2)} ${\"k=v=w\".split_once(\"=\")} ${\"k\".split_once(\"=\")} ${\" a  b\\tc\\n\".words()}\")"
        ),
        "[\"a\", \"b,c\"] Some((\"k\", \"v=w\")) None [\"a\", \"b\", \"c\"]"
    );
}

#[test]
fn split_into_no_pieces_is_an_error() {
    assert_eq!(
        first_error(&in_main("    println(\"${\"a,b\".split(\",\", 0)}\")")).0,
        "`split` requires `limit >= 1`"
    );
}

#[test]
fn replace_takes_a_limit_and_case_is_ignored_or_raised() {
    assert_eq!(
        printed(
            "    println(\"${\"aaaa\".replace(\"a\", \"b\", 2)} ${\"aaaa\".replace(\"a\", \"b\")} ${\"Straße\".equals_ignore_case(\"STRAßE\")} ${\"a\".equals_ignore_case(\"b\")} ${\"élan vital\".capitalize()}\")"
        ),
        "bbaa bbbb true false Élan vital"
    );
}

#[test]
fn count_of_an_empty_part_is_an_error() {
    assert_eq!(
        first_error(&in_main("    println(\"${\"abc\".count(\"\")}\")")),
        (
            "`count` requires `part != \"\"`".to_string(),
            "the number of characters is `text.len()`".to_string()
        )
    );
}

#[test]
fn a_text_is_of_a_class_when_every_character_is() {
    assert_eq!(
        printed(
            "    println(\"${\"Ab\".is_letter()} ${\"Ab1\".is_letter()} ${\"\".is_letter()} ${\"٣7\".is_digit()} ${\"½\".is_digit()} ${\" \\t\\u{3000}\".is_whitespace()}\")\n    println(\"${\"ÄB\".is_upper()} ${\"Äb\".is_upper()} ${\"äb\".is_lower()} ${\"«!»\".is_punctuation()} ${\"+\".is_punctuation()}\")"
        ),
        "true false false true false true\ntrue false true true false"
    );
}

#[test]
fn code_points_go_to_a_text_and_back() {
    assert_eq!(
        printed(
            "    let points = \"Aé😀\".code_points()\n    println(\"${points} ${String.from_code_points(points) ?? \"\"}\")"
        ),
        "[65, 233, 128512] Aé😀"
    );
}

#[test]
fn a_code_point_that_is_no_character_gives_none() {
    assert_eq!(
        printed(
            "    println(\"${String.from_code_points([55296])} ${String.from_code_points([-1])} ${String.from_code_points([1114112])}\")"
        ),
        "None None None"
    );
}

#[test]
fn bytes_tell_whether_they_are_utf8() {
    let path = std::env::temp_dir().join(format!("rsc-text-invalid-{}.bin", std::process::id()));
    std::fs::write(&path, [0x61, 0xff, 0x62]).expect("the file is written");
    let source = format!(
        "use std/fs::{{Fs, Error}}\n\nfn main() -> Result<(), Error> !Fs {{\n    let bad = Fs.read_bytes(\"{}\")?\n    println(\"${{bad.is_utf8()}} ${{Bytes.from_utf8(\"é\").is_utf8()}}\")\n    Ok(())\n}}\n",
        path.display()
    );

    let output = run_source(&source);

    std::fs::remove_file(&path).expect("the file is removed");
    assert_eq!(output, Ok("false true".to_string()));
}

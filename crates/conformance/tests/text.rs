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
fn appending_to_a_text_that_the_loop_also_asks_stays_in_place() {
    let started = Instant::now();

    let output = printed(
        "    var s = \"\"\n    for _ in 0..1000000 {\n        if !s.is_empty() {\n            s = \"${s},\"\n        }\n        s = \"${s}x\"\n    }\n    println(\"${s.len()}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("1999999", true)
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

#[test]
fn whole_numbers_go_to_a_base_and_back() {
    assert_eq!(
        printed(
            "    let smallest = 0 - 9223372036854775807 - 1\n    for n in [255, -255, 0, smallest] {\n        for base in [2, 8, 16, 36] {\n            assert_eq(Int.parse(n.to_base(base), base), Some(n))\n        }\n    }\n    println(\"${255.to_base(16)} ${(-5).to_base(2)} ${smallest.to_base(16)} ${Int.parse(\"FF\", 16)}\")"
        ),
        "ff -101 -8000000000000000 Some(255)"
    );
}

#[test]
fn int_parse_in_a_base_reads_one_form() {
    assert_eq!(
        printed(
            "    println(\"${Int.parse(\"+1\", 16)} ${Int.parse(\"g\", 16)} ${Int.parse(\"\", 2)} ${Int.parse(\"-\", 2)} ${Int.parse(\"12\", 2)} ${Int.parse(\"8000000000000000\", 16)} ${Int.parse(\"7\")}\")"
        ),
        "None None None None None None Some(7)"
    );
}

#[test]
fn a_base_outside_2_to_36_is_an_error() {
    assert_eq!(
        first_error(&in_main("    println(255.to_base(37))")),
        (
            "`to_base` needs a base from 2 to 36, found `37`".to_string(),
            "16 is hexadecimal, 8 octal and 2 binary".to_string()
        )
    );
}

#[test]
fn a_base_only_known_when_it_runs_is_checked_then() {
    assert_eq!(
        run_source(&in_main(
            "    let base = Int.parse(\"1\") ?? 10\n    println(\"${Int.parse(\"1\", base)}\")"
        )),
        Err("`Int.parse` needs a base from 2 to 36, found 1".to_string())
    );
}

#[test]
fn bool_parse_reads_true_and_false_only() {
    assert_eq!(
        printed(
            "    println(\"${Bool.parse(\"true\")} ${Bool.parse(\"false\")} ${Bool.parse(\"True\")} ${Bool.parse(\"1\")}\")"
        ),
        "Some(true) Some(false) None None"
    );
}

#[test]
fn a_quoted_text_is_unquoted_to_the_same_text() {
    assert_eq!(
        printed(
            "    let s = \"a\\\"b\\\\c\\n\\t\\u{1}\\${x} é\"\n    let q = s.quote()\n    println(q)\n    println(\"${q.unquote() == Some(s)} ${\"\\\"\\\\u{e9}\\\"\".unquote() ?? \"\"}\")"
        ),
        "\"a\\\"b\\\\c\\n\\t\\u{1}\\${x} é\"\ntrue é"
    );
}

#[test]
fn unquote_of_what_is_no_string_literal_is_none() {
    assert_eq!(
        printed(
            "    let read = for text in [\"a\", \"\\\"a\", \"\\\"a\\\"b\\\"\", \"\\\"\\\\q\\\"\", \"\\\"\\\\u{d800}\\\"\", \"\\\"\\\\u{}\\\"\", \"\\\"\\${x}\\\"\", \"\\\"$x\\\"\"] {\n        text.unquote()\n    }\n    println(\"${read}\")"
        ),
        "[None, None, None, None, None, None, None, Some(\"$x\")]"
    );
}

#[test]
fn a_float_is_written_with_a_number_of_fractional_digits() {
    assert_eq!(
        printed(
            "    let zero = 0.0\n    println(\"${2.5.to_fixed(2)} ${2.675.to_fixed(2)} ${0.125.to_fixed(2)} ${(0.1 + 0.2).to_fixed(2)} ${1234.5.to_fixed(0)} ${(zero / zero).to_fixed(2)}\")"
        ),
        "2.50 2.67 0.12 0.30 1234 NaN"
    );
}

#[test]
fn a_float_in_exponent_form_reads_back_as_json() {
    assert_eq!(
        run_source(
            "use std/json\n\nfn main() {\n    let written = 12345.678.to_exponential(2)\n    println(\"${written} ${0.00012.to_exponential(1)} ${json::decode<Float>(written)}\")\n}\n"
        ),
        Ok("1.23e4 1.2e-4 Ok(12300)".to_string())
    );
}

#[test]
fn fractional_digits_outside_0_to_100_are_an_error() {
    assert_eq!(
        first_error(&in_main("    println(1.5.to_fixed(101))")).0,
        "`to_fixed` needs a number of fractional digits from 0 to 100, found `101`"
    );
}

#[test]
fn replace_a_negative_number_of_times_is_an_error() {
    assert_eq!(
        first_error(&in_main("    println(\"aa\".replace(\"a\", \"b\", -1))")).0,
        "`replace` requires `limit >= 0`"
    );
}

#[test]
fn to_base_with_a_base_only_known_when_it_runs_is_checked_then() {
    assert_eq!(
        run_source(&in_main(
            "    let base = Int.parse(\"40\") ?? 16\n    println(255.to_base(base))"
        )),
        Err("`to_base` needs a base from 2 to 36, found 40".to_string())
    );
}

#[test]
fn fractional_digits_only_known_when_it_runs_are_checked_then() {
    assert_eq!(
        run_source(&in_main(
            "    let places = Int.parse(\"-1\") ?? 2\n    println(1.5.to_fixed(places))"
        )),
        Err("`to_fixed` needs a number of fractional digits from 0 to 100, found -1".to_string())
    );
}

#[test]
fn lines_drop_their_breaks_and_a_break_at_the_end_starts_no_line() {
    let output = printed(r#"    println("${"a\r\nb\n\nc\n".lines()} ${"".lines()}")"#);

    assert_eq!(output, r#"["a", "b", "", "c"] []"#);
}

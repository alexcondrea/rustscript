//! `std/regex`: a pattern read once into a `Regex`, then matched, found,
//! replaced and split by, with positions in characters.

use rsc_conformance::{check_source, run_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/regex::{{Regex, Error}}\n\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn a_bad_pattern_is_an_invalid_error_that_says_what_is_wrong() {
    let output = printed(
        r#"    let pattern = "ab(c"
    let re = regex::parse(pattern)?"#,
    );

    assert_eq!(
        output,
        "error: pattern `ab(c` is not a regular expression: found open group without closing ')' ErrorKind::Invalid"
    );
}

#[test]
fn is_match_finds_the_pattern_anywhere() {
    let output = printed(
        r#"    let re = regex::parse("\\d+")?
    println("${regex::is_match(re, "room 12")} ${regex::is_match(re, "room")}")"#,
    );

    assert_eq!(output, "true false");
}

#[test]
fn find_gives_positions_in_characters_and_groups_by_number_and_name() {
    let output = printed(
        r#"    let re = regex::parse("(?<year>\\d{4})-(\\d{2})(x)?")?
    match regex::find(re, "été 2026-12") {
        Some(found) => println("${found.text} ${found.start} ${found.end} ${found.groups[2]} ${found.named["year"]} ${found.groups[3]}"),
        None => println("none"),
    }"#,
    );

    assert_eq!(
        output,
        r#"2026-12 4 11 Some(Group { text: "12", start: 9, end: 11 }) Some(Group { text: "2026", start: 4, end: 8 }) None"#
    );
}

#[test]
fn find_without_a_match_is_none() {
    let output = printed(
        r#"    let re = regex::parse("z")?
    println("${regex::find(re, "abc")}")"#,
    );

    assert_eq!(output, "None");
}

#[test]
fn find_all_takes_every_match_up_to_the_limit() {
    let output = printed(
        r#"    let re = regex::parse("[a-z]+")?
    let all = regex::find_all(re, "ab 1 cd ef")
    var texts: List<String> = []
    for found in all {
        texts.push("${found.text}@${found.start}")
    }
    println("${texts} ${regex::find_all(re, "ab cd", 1).len()} ${regex::find_all(re, "ab", 0).len()}")"#,
    );

    assert_eq!(output, r#"["ab@0", "cd@5", "ef@8"] 1 0"#);
}

#[test]
fn replace_expands_groups_by_number_and_name() {
    let output = printed(
        r#"    let re = regex::parse("(?<y>\\d{4})-(\\d{2})")?
    let text = "1999-01 and 2000-02"
    println("${regex::replace(re, text, "$2/\${y}")} | ${regex::replace(re, text, "$$", 1)}")"#,
    );

    assert_eq!(output, "01/1999 and 02/2000 | $ and 2000-02");
}

#[test]
fn split_cuts_at_every_match_up_to_the_limit() {
    let output = printed(
        r#"    let re = regex::parse("\\s*,\\s*")?
    println("${regex::split(re, "a , b,c")} ${regex::split(re, "a,b,c", 2)}")"#,
    );

    assert_eq!(output, r#"["a", "b", "c"] ["a", "b,c"]"#);
}

#[test]
fn escape_takes_every_character_as_it_is() {
    let output = printed(
        r#"    let re = regex::parse(regex::escape("1+1=2?"))?
    println("${regex::escape("1+1=2?")} ${regex::is_match(re, "1+1=2?")} ${regex::is_match(re, "11=2")}")"#,
    );

    assert_eq!(output, r#"1\+1=2\? true false"#);
}

#[test]
fn a_regex_not_made_by_parse_with_a_bad_pattern_stops_the_program() {
    let output = printed(
        r#"    let forged = Regex { pattern: "(" }
    println("${regex::is_match(forged, "x")}")"#,
    );

    assert!(
        output.contains("make a `Regex` with `regex::parse`"),
        "{output}"
    );
}

#[test]
fn a_bad_literal_pattern_is_a_compile_error() {
    let diagnostics = check_source(
        "use std/regex::{Regex, Error}\n\nfn digits() -> Result<Regex, Error> {\n    regex::parse(\"[0-9\")\n}\n",
    );

    let messages: Vec<&str> = diagnostics.iter().map(|d| d.message.as_str()).collect();

    assert_eq!(
        messages,
        ["pattern `[0-9` is not a regular expression: found unclosed character class"]
    );
}

#[test]
fn a_unicode_class_is_an_invalid_error() {
    let output = printed(
        r#"    let pattern = "\\p{L}+"
    let re = regex::parse(pattern)?"#,
    );

    assert_eq!(
        output,
        "error: pattern `\\p{L}+` is not a regular expression: Unicode character classes are not supported ErrorKind::Invalid"
    );
}

#[test]
fn a_literal_pattern_with_a_unicode_class_is_a_compile_error_that_says_what_to_write() {
    let diagnostics = check_source(
        "use std/regex::{Regex, Error}\n\nfn letters() -> Result<Regex, Error> {\n    regex::parse(\"\\\\p{L}+\")\n}\n",
    );

    let reported: Vec<(&str, Option<&str>)> = diagnostics
        .iter()
        .map(|d| (d.message.as_str(), d.help.as_deref()))
        .collect();

    assert_eq!(
        reported,
        [(
            "pattern `\\p{L}+` is not a regular expression: Unicode character classes are not supported",
            Some(
                "a pattern has no `\\p{...}` classes, look-around, back references or class intersection and difference, and `\\w`, `\\d`, `\\s`, `\\b` and `(?i)` are ASCII only; write the characters out, as in `[a-zA-Zà-ÿ]`"
            )
        )]
    );
}

#[test]
fn word_digit_and_space_classes_are_ascii_only() {
    let output = printed(
        r#"    let word = regex::parse("^\\w+$")?
    let digit = regex::parse("^\\d$")?
    let space = regex::parse("^\\s$")?
    println("${regex::is_match(word, "abc_1")} ${regex::is_match(word, "é")} ${regex::is_match(digit, "\u{663}")} ${regex::is_match(space, "\u{a0}")}")"#,
    );

    assert_eq!(output, "true false false false");
}

#[test]
fn a_word_boundary_sees_a_non_ascii_letter_as_no_word_character() {
    let output = printed(
        r#"    let re = regex::parse("\\bx")?
    println("${regex::is_match(re, "éx")} ${regex::is_match(re, "ax")}")"#,
    );

    assert_eq!(output, "true false");
}

#[test]
fn case_insensitive_matching_folds_ascii_letters_only() {
    let output = printed(
        r#"    let ascii = regex::parse("(?i)abc")?
    let accented = regex::parse("(?i)é")?
    println("${regex::is_match(ascii, "ABC")} ${regex::is_match(accented, "É")}")"#,
    );

    assert_eq!(output, "true false");
}

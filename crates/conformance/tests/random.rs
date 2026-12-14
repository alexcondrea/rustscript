//! `std/random`: the capability `Random` draws numbers and orders, and a
//! test fixes what it gives with `mock`.

use rsc_conformance::{check_source, run_source, run_test_source};

const HEADER: &str = "use std/random::{Random}\n\n";

fn first_error(source: &str) -> (String, String) {
    let errors = check_source(source);
    let error = errors.first().expect("an error");
    (
        error.message.clone(),
        error.help.clone().unwrap_or_default(),
    )
}

#[test]
fn int_stays_in_its_range_and_reaches_both_ends() {
    let source = format!(
        "{HEADER}use std/list\n\nfn main() !Random {{\n    var seen: List<Int> = []\n    var outside = 0\n    for _ in 0..2000 {{\n        let n = Random.int(-2, 2)\n        if n < -2 || n >= 2 {{\n            outside += 1\n        }}\n        if !seen.contains(n) {{\n            seen.push(n)\n        }}\n    }}\n    println(\"${{outside}} ${{seen.len()}}\")\n}}\n"
    );

    assert_eq!(run_source(&source), Ok("0 4".to_string()));
}

#[test]
fn float_is_at_least_zero_and_below_one() {
    let source = format!(
        "{HEADER}fn main() !Random {{\n    var outside = 0\n    for _ in 0..2000 {{\n        let f = Random.float()\n        if f < 0.0 || f >= 1.0 {{\n            outside += 1\n        }}\n    }}\n    println(\"${{outside}}\")\n}}\n"
    );

    assert_eq!(run_source(&source), Ok("0".to_string()));
}

#[test]
fn shuffle_keeps_every_element() {
    let source = format!(
        "{HEADER}use std/list\n\nfn main() !Random {{\n    let shuffled = Random.shuffle([5, 3, 1, 4, 2])\n    println(\"${{shuffled.len()}} ${{shuffled.sort_by_key(fn(x) {{ x }})}}\")\n}}\n"
    );

    assert_eq!(run_source(&source), Ok("5 [1, 2, 3, 4, 5]".to_string()));
}

#[test]
fn choice_picks_an_element_or_none_from_an_empty_list() {
    let source = format!(
        "{HEADER}fn main() !Random {{\n    let none: List<Int> = []\n    let picked = Random.choice([7, 8, 9]) ?? 0\n    println(\"${{picked >= 7 && picked <= 9}} ${{Random.choice(none)}}\")\n}}\n"
    );

    assert_eq!(run_source(&source), Ok("true None".to_string()));
}

#[test]
fn an_empty_range_written_in_the_source_is_a_compile_error() {
    assert_eq!(
        first_error(&format!(
            "{HEADER}fn main() !Random {{\n    println(\"${{Random.int(3, 3)}}\")\n}}\n"
        )),
        (
            "`Random.int` requires `end > start`".to_string(),
            "the range `start..end` holds at least one number: `end` is greater than `start`"
                .to_string()
        )
    );
}

#[test]
fn an_empty_range_known_when_it_runs_stops_the_program() {
    assert_eq!(
        run_source(&format!(
            "{HEADER}fn main() !Random {{\n    let end = Int.parse(\"0\") ?? 1\n    println(\"${{Random.int(0, end)}}\")\n}}\n"
        )),
        Err("`Random.int` requires `end > start`: the range `start..end` holds at least one number: `end` is greater than `start`".to_string())
    );
}

#[test]
fn a_caller_of_random_declares_the_capability() {
    assert_eq!(
        first_error(&format!(
            "{HEADER}fn roll() -> Int {{\n    Random.int(1, 7)\n}}\n\nfn main() {{\n    println(\"${{roll()}}\")\n}}\n"
        ))
        .0,
        "function `roll` uses capability `Random`, which requires `!Random` in its signature"
    );
}

#[test]
fn a_mock_fixes_what_random_gives() {
    let source = format!(
        "{HEADER}fn roll() -> Int !Random {{\n    Random.int(1, 7)\n}}\n\nfn deal(cards: List<String>) -> List<String> !Random {{\n    Random.shuffle(cards)\n}}\n\ntest \"dice and cards\" {{\n    var draws = 0\n    let rolls = mock Random {{\n        int(start, end) => {{\n            draws += 1\n            end - draws\n        }},\n    }} in {{\n        [roll(), roll()]\n    }}\n    let hand = mock Random {{\n        shuffle(items) => items,\n        choice(items) => items[1],\n    }} in {{\n        (deal([\"ace\", \"king\"]), Random.choice([\"ace\", \"king\"]))\n    }}\n    println(\"${{rolls}} ${{hand}}\")\n}}\n"
    );

    assert_eq!(
        run_test_source(&source),
        Ok("[6, 5] ([\"ace\", \"king\"], Some(\"king\"))".to_string())
    );
}

#[test]
fn bytes_gives_as_many_bytes_as_asked_and_differs_each_time() {
    let source = format!(
        "{HEADER}fn main() !Random {{\n    let a = Random.bytes(32)\n    let b = Random.bytes(32)\n    println(\"${{a.len()}} ${{Random.bytes(0).len()}} ${{a != b}}\")\n}}\n"
    );

    assert_eq!(run_source(&source), Ok("32 0 true".to_string()));
}

#[test]
fn a_negative_byte_count_written_in_the_source_is_a_compile_error() {
    assert_eq!(
        first_error(&format!(
            "{HEADER}fn main() !Random {{\n    println(\"${{Random.bytes(-1).len()}}\")\n}}\n"
        ))
        .0,
        "`Random.bytes` requires `count >= 0 && count <= 1073741824`".to_string()
    );
}

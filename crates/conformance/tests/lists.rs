//! Lists and maps changed in place: building one element by element takes
//! time in proportion to its length, and a copy taken before stays as it was.

use std::time::{Duration, Instant};

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/list\nuse std/map\n\nstruct Bag {{\n    items: List<Int>,\n}}\n\nimpl Bag {{\n    fn add(mut self, x: Int) {{\n        self.items.push(x)\n    }}\n}}\n\nfn main() {{\n{body}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn pushing_to_a_list_in_a_loop_takes_time_in_proportion_to_its_length() {
    let started = Instant::now();

    let output = printed(
        "    var xs: List<Int> = []\n    for i in 0..300000 {\n        xs.push(i)\n    }\n    println(\"${xs.len()}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("300000", true)
    );
}

#[test]
fn pushing_to_a_list_inside_a_struct_and_a_list_stays_in_place() {
    let started = Instant::now();

    let output = printed(
        "    var bag = Bag { items: [] }\n    var rows: List<List<Int>> = [[], []]\n    for i in 0..150000 {\n        bag.items.push(i)\n        rows[1].push(i)\n    }\n    println(\"${bag.items.len()} ${(rows[1] ?? []).len()}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("150000 150000", true)
    );
}

#[test]
fn changing_a_list_or_a_map_leaves_a_copy_taken_before_unchanged() {
    assert_eq!(
        printed(
            "    var bag = Bag { items: [1] }\n    let before = bag\n    bag.items.push(2)\n    var m = {\"a\": 1, \"b\": 2}\n    let kept = m\n    let gone = m.remove(\"a\") ?? 0\n    println(\"${before.items.len()} ${bag.items.len()} ${gone} ${kept.len()} ${m.len()}\")"
        ),
        "1 2 1 2 1"
    );
}

#[test]
fn an_argument_that_assigns_the_list_runs_before_the_push() {
    assert_eq!(
        printed(
            "    var xs = [1]\n    xs.push({\n        xs = [7, 8]\n        9\n    })\n    println(\"${xs.len()}\")"
        ),
        "2"
    );
}

#[test]
fn a_mut_self_method_that_pushes_to_a_field_stays_in_place() {
    let started = Instant::now();

    let output = printed(
        "    var bag = Bag { items: [] }\n    let before = bag\n    for i in 0..150000 {\n        bag.add(i)\n    }\n    println(\"${before.items.len()} ${bag.items.len()}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("0 150000", true)
    );
}

#[test]
fn writing_new_keys_to_a_map_in_a_loop_takes_time_in_proportion_to_its_size() {
    let started = Instant::now();

    let output = printed(
        "    var m: Map<Int, Int> = {}\n    for i in 0..300000 {\n        m[i] = i\n    }\n    println(\"${m.len()} ${m[299999] ?? 0}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("300000 299999", true)
    );
}

#[test]
fn a_map_keeps_its_insertion_order_when_a_key_is_removed_and_written_again() {
    assert_eq!(
        printed(
            "    var m = {\"a\": 1, \"b\": 2, \"c\": 3}\n    let _ = m.remove(\"a\")\n    m[\"b\"] = 5\n    m[\"a\"] = 9\n    println(\"${m.keys().join(\",\")} ${m[\"b\"] ?? 0}\")"
        ),
        "b,c,a 5"
    );
}

#[test]
fn equal_keys_written_differently_find_the_same_entry() {
    assert_eq!(
        printed(
            "    var m: Map<Decimal, String> = {}\n    m[1.0d] = \"one\"\n    var f: Map<Float, Int> = {}\n    f[0.0] = 1\n    f[-0.0] = 2\n    println(\"${m[1.00d] ?? \"none\"} ${f.len()} ${f[0.0] ?? 0}\")"
        ),
        "one 1 2"
    );
}

#[test]
fn a_map_key_that_is_a_map_is_found_whatever_the_order_of_its_entries() {
    assert_eq!(
        printed(
            "    var m: Map<Map<String, Int>, Int> = {}\n    m[{\"a\": 1, \"b\": 2}] = 7\n    println(\"${m[{\"b\": 2, \"a\": 1}] ?? 0}\")"
        ),
        "7"
    );
}

#[test]
fn sort_by_keeps_equal_elements_in_their_order() {
    assert_eq!(
        printed(
            "    let pairs = [(2, \"a\"), (1, \"b\"), (2, \"c\"), (1, \"d\")]\n    let sorted = pairs.sort_by(fn(x, y) {\n        let (a, _) = x\n        let (b, _) = y\n        a - b\n    })\n    let names = for pair in sorted {\n        let (_, name) = pair\n        name\n    }\n    println(names.join(\",\"))"
        ),
        "b,d,a,c"
    );
}

#[test]
fn sort_by_takes_time_in_proportion_to_n_log_n() {
    let started = Instant::now();

    let output = printed(
        "    var xs: List<Int> = []\n    for i in 0..50000 {\n        xs.push((i * 7919) % 50000)\n    }\n    let sorted = xs.sort_by(fn(a, b) { a - b })\n    println(\"${sorted[0] ?? -1} ${sorted[49999] ?? -1}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("0 49999", true)
    );
}

#[test]
fn reading_an_element_or_passing_the_list_on_leaves_no_copy_behind() {
    let started = Instant::now();

    let output = printed(
        "    var xs: List<Int> = [0]\n    var seen = 0\n    for i in 0..150000 {\n        seen = seen + (xs[0] ?? 0) + count(xs)\n        xs.push(i)\n    }\n    println(\"${xs.len()} ${seen > 0}\")\n}\n\nfn count(items: List<Int>) -> Int {\n    items.len()",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("150001 true", true)
    );
}

#[test]
fn a_list_rebuilt_from_itself_keeps_a_copy_taken_before() {
    assert_eq!(
        printed(
            "    var xs = [3, 1, 2]\n    let kept = xs\n    xs = xs.sort_by_key(fn(x) { x })\n    println(\"${kept} ${xs}\")"
        ),
        "[3, 1, 2] [1, 2, 3]"
    );
}

#[test]
fn reading_a_field_before_pushing_to_it_leaves_no_copy_behind() {
    let started = Instant::now();

    let output = printed(
        "    var bag = Bag { items: [] }\n    for i in 0..150000 {\n        if bag.items.len() < 1000000 {\n            bag.items.push(i)\n        }\n    }\n    println(\"${bag.items.len()}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("150000", true)
    );
}

#[test]
fn a_field_rebuilt_by_its_own_method_keeps_a_copy_taken_before() {
    assert_eq!(
        printed(
            "    var bag = Bag { items: [3, 1, 2] }\n    let kept = bag\n    bag.items = bag.items.sort_by_key(fn(x) { x })\n    println(\"${kept.items} ${bag.items}\")"
        ),
        "[3, 1, 2] [1, 2, 3]"
    );
}

//! What `std/list` and `std/map` add to find, cut, order and combine lists
//! and maps, and a list used as a priority queue.

use std::time::{Duration, Instant};

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/list\nuse std/map\n\nstruct Job {{\n    name: String,\n    priority: Int,\n}}\n\nfn main() {{\n{body}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn index_of_is_the_first_position_or_none() {
    assert_eq!(
        printed("    let xs = [3, 1, 4, 1]\n    println(\"${xs.index_of(1)} ${xs.index_of(7)}\")"),
        "Some(1) None"
    );
}

#[test]
fn slice_cuts_from_start_to_before_end_and_stops_at_the_end_of_the_list() {
    assert_eq!(
        printed(
            "    let xs = [1, 2, 3, 4, 5]\n    println(\"${xs.slice(1, 3)} ${xs.slice(3)} ${xs.slice(2, 99)} ${xs.slice(9)}\")"
        ),
        "[2, 3] [4, 5] [3, 4, 5] []"
    );
}

#[test]
fn slice_with_a_negative_start_is_a_run_time_error() {
    assert!(
        printed("    let start = [1].len() - 2\n    println(\"${[1, 2].slice(start)}\")")
            .contains("positions count elements from 0")
    );
}

#[test]
fn slice_with_an_end_before_its_start_is_a_run_time_error() {
    assert!(
        printed("    let end = [1].len()\n    println(\"${[1, 2, 3].slice(2, end)}\")")
            .contains("the end of a slice comes at or after its start")
    );
}

#[test]
fn reverse_dedupe_and_chunk_build_new_lists() {
    assert_eq!(
        printed(
            "    let xs = [1, 1, 2, 2, 1]\n    println(\"${xs.reverse()} ${xs.dedupe()} ${xs.chunk(2)} ${xs}\")"
        ),
        "[1, 2, 2, 1, 1] [1, 2, 1] [[1, 1], [2, 2], [1]] [1, 1, 2, 2, 1]"
    );
}

#[test]
fn chunk_of_size_zero_is_a_run_time_error() {
    assert!(
        printed("    let size = [1].len() - 1\n    println(\"${[1].chunk(size)}\")")
            .contains("a chunk holds one element or more")
    );
}

#[test]
fn min_max_and_is_sorted_compare_in_natural_order() {
    assert_eq!(
        printed(
            "    let xs = [\"pear\", \"apple\", \"fig\"]\n    let none: List<Int> = []\n    println(\"${xs.min()} ${xs.max()} ${xs.is_sorted()} ${[1, 2, 2].is_sorted()} ${none.max()}\")"
        ),
        "Some(\"apple\") Some(\"pear\") false true None"
    );
}

#[test]
fn binary_search_gives_the_position_and_whether_it_was_found() {
    assert_eq!(
        printed(
            "    let xs = [1, 3, 3, 5]\n    println(\"${xs.binary_search(3)} ${xs.binary_search(4)} ${xs.binary_search(9)}\")"
        ),
        "(1, true) (3, false) (4, false)"
    );
}

#[test]
fn a_heap_gives_its_elements_back_smallest_key_first() {
    assert_eq!(
        printed(
            "    var queue: List<Job> = []\n    for job in [Job { name: \"c\", priority: 3 }, Job { name: \"a\", priority: 1 }, Job { name: \"b\", priority: 2 }, Job { name: \"a2\", priority: 1 }] {\n        queue = queue.heap_push(job, fn(j) { j.priority })\n    }\n    let order = for _ in 0..10 {\n        let Some(top) = queue[0] else { break }\n        queue = queue.heap_pop(fn(j) { j.priority })\n        \"${top.priority}\"\n    }\n    println(\"${order.join(\",\")} ${queue.len()} ${queue.heap_pop(fn(j) { j.priority }).len()}\")"
        ),
        "1,1,2,3 0 0"
    );
}

#[test]
fn pushing_to_and_popping_from_a_heap_takes_time_in_proportion_to_n_log_n() {
    let started = Instant::now();

    let output = printed(
        "    var queue: List<Int> = []\n    for i in 0..100000 {\n        queue = queue.heap_push((i * 7919) % 100000, fn(x) { x })\n    }\n    var sorted = true\n    var last = 0 - 1\n    for _ in 0..100000 {\n        let Some(top) = queue[0] else { break }\n        queue = queue.heap_pop(fn(x) { x })\n        sorted = sorted && top >= last\n        last = top\n    }\n    println(\"${sorted} ${queue.len()}\")",
    );

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("true 0", true)
    );
}

#[test]
fn merge_adds_the_entries_of_another_map_whose_values_win() {
    assert_eq!(
        printed(
            "    let a = {\"x\": 1, \"y\": 2}\n    println(\"${a.merge({\"y\": 5, \"z\": 3})} ${a}\")"
        ),
        "{\"x\": 1, \"y\": 5, \"z\": 3} {\"x\": 1, \"y\": 2}"
    );
}

#[test]
fn min_and_max_of_two_numbers_or_durations() {
    assert_eq!(
        printed(
            "    let a = 3\n    println(\"${a.min(5)} ${a.max(5)} ${2.5.max(1.25)} ${1.5d.min(1.25d)} ${Duration.seconds(3).min(Duration.ms(10))}\")"
        ),
        "3 5 2.5 1.25 10ms"
    );
}

#[test]
fn min_and_max_of_two_texts_dates_or_times() {
    assert_eq!(
        printed(
            "    let early = DateTime.from_unix(0)\n    let late = DateTime.from_unix(86400)\n    println(\"${\"pear\".min(\"apple\")} ${\"pear\".max(\"apple\")} ${late.min(early)} ${early.date().max(late.date())}\")"
        ),
        "apple pear 1970-01-01T00:00:00Z 1970-01-02"
    );
}

#[test]
fn compare_gives_the_order_of_two_values_as_sort_by_takes_it() {
    assert_eq!(
        printed(
            "    let jobs = [Job { name: \"b\", priority: 1 }, Job { name: \"a\", priority: 1 }, Job { name: \"c\", priority: 2 }]\n    let ordered = jobs.sort_by(fn(x, y) {\n        if x.priority != y.priority {\n            y.priority.compare(x.priority)\n        } else {\n            x.name.compare(y.name)\n        }\n    })\n    println(\"${ordered[0]?.name} ${ordered[1]?.name} ${ordered[2]?.name}\")"
        ),
        "Some(\"c\") Some(\"a\") Some(\"b\")"
    );
}

#[test]
fn compare_is_minus_one_zero_or_one_and_puts_nan_last() {
    assert_eq!(
        printed(
            "    let nan = 0.0 / 0.0\n    println(\"${1.compare(2)} ${2.compare(2)} ${3.compare(2)} ${nan.compare(1.0)} ${1.5d.compare(1.50d)} ${Duration.hours(1).compare(Duration.minutes(30))} ${DateTime.from_unix(0).date().compare(DateTime.from_unix(0).date())}\")"
        ),
        "-1 0 1 1 0 1 0"
    );
}

#[test]
fn min_of_an_int_and_a_float_is_a_type_error() {
    assert!(
        printed("    let a = 3\n    println(\"${a.min(2.5)}\")")
            .contains("expected `Int`, found `Float`")
    );
}

#[test]
fn a_heap_kept_in_a_field_takes_time_in_proportion_to_n_log_n() {
    let started = Instant::now();

    let output = run_source(
        "use std/list\n\nstruct Scheduler {\n    queue: List<Int>,\n}\n\nfn main() {\n    var scheduler = Scheduler { queue: [] }\n    for i in 0..100000 {\n        scheduler.queue = scheduler.queue.heap_push(100000 - i, fn(x) { x })\n    }\n    println(\"${scheduler.queue[0] ?? 0} ${scheduler.queue.len()}\")\n}\n",
    )
    .unwrap_or_else(|error| error);

    assert_eq!(
        (output.as_str(), started.elapsed() < Duration::from_secs(15)),
        ("1 100000", true)
    );
}

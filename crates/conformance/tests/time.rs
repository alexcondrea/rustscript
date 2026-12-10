//! Times: `Duration` arithmetic and text, calendar parts of `Date` and
//! `DateTime`, calendar arithmetic, layouts, time zones with their summer
//! time changes, the `Clock` readings, and how the time values travel
//! through JSON and SQL.

use rsc_conformance::{check_source, run_source, run_test_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "fn main() {{\n    let berlin = Zone.named(\"Europe/Berlin\") ?? Zone.utc()\n{body}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

fn first_error(source: &str) -> (String, String) {
    let errors = check_source(source);
    let error = errors.first().expect("an error");
    (
        error.message.clone(),
        error.help.clone().unwrap_or_default(),
    )
}

fn date(text: &str) -> String {
    format!("(Date.parse(\"{text}\") ?? DateTime.from_unix(0).date())")
}

fn at(text: &str) -> String {
    format!("(DateTime.parse(\"{text}\") ?? DateTime.from_unix(0))")
}

#[test]
fn duration_arithmetic_and_text() {
    assert_eq!(
        printed(
            "    let d = Duration.hours(1) + Duration.minutes(30)\n    println(\"${d} ${-d} ${d * 2} ${d / 4} ${d - Duration.hours(2)} ${Duration.ms(1500)} ${Duration.nanos(0)}\")"
        ),
        "1h30m0s -1h30m0s 3h0m0s 22m30s -30m0s 1.5s 0s"
    );
}

#[test]
fn duration_in_whole_units_is_cut_toward_zero() {
    assert_eq!(
        printed(
            "    let d = Duration.parse(\"-1h59m\") ?? Duration.nanos(0)\n    println(\"${d.hours()} ${d.minutes()} ${d.abs()} ${d.round(Duration.hours(1))} ${d.truncate(Duration.hours(1))}\")"
        ),
        "-1 -119 1h59m0s -2h0m0s -1h0m0s"
    );
}

#[test]
fn duration_parse_reads_units_and_fractions() {
    assert_eq!(
        printed(
            "    println(\"${Duration.parse(\"1.5h\")} ${Duration.parse(\"2h45m30.5s\")} ${Duration.parse(\"250us\")} ${Duration.parse(\"0\")}\")"
        ),
        "Some(1h30m0s) Some(2h45m30.5s) Some(250µs) Some(0s)"
    );
}

#[test]
fn duration_parse_of_text_without_a_unit_is_none() {
    assert_eq!(
        printed("    println(\"${Duration.parse(\"90\")} ${Duration.parse(\"1d\")}\")"),
        "None None"
    );
}

#[test]
fn duration_constructor_too_large_is_a_run_time_error() {
    assert!(
        printed("    println(\"${Duration.hours(9000000)}\")")
            .contains("longer than a Duration holds")
    );
}

#[test]
fn date_time_plus_and_minus_duration_and_difference() {
    let start = at("2024-01-31T10:00:00Z");
    let end = at("2024-02-01T12:30:00Z");
    assert_eq!(
        printed(&format!(
            "    println(\"${{{start} + Duration.hours(2)}} ${{{start} - Duration.minutes(1)}} ${{{end} - {start}}} ${{{start} < {end}}}\")"
        )),
        "2024-01-31T12:00:00Z 2024-01-31T09:59:00Z 26h30m0s true"
    );
}

#[test]
fn duration_plus_date_time_names_the_order() {
    let source = "fn main() {\n    let hour = Duration.hours(1)\n    let start = DateTime.from_unix(0)\n    println(\"${hour + start}\")\n}\n";
    assert_eq!(
        first_error(source),
        (
            "a `Duration` is added to a `DateTime`, not the other way round".to_string(),
            "write `start + hour`".to_string()
        )
    );
}

#[test]
fn date_minus_date_points_to_days_until() {
    let source =
        "fn main() {\n    let a = DateTime.from_unix(0).date()\n    println(\"${a - a}\")\n}\n";
    assert_eq!(
        first_error(source),
        (
            "`-` cannot be applied to a `Date`".to_string(),
            "`earlier.days_until(later)` is the number of days between two dates".to_string()
        )
    );
}

#[test]
fn sub_second_precision_is_kept_and_whole_seconds_print_as_before() {
    assert_eq!(
        printed(
            "    let t = DateTime.parse(\"2024-01-31T10:00:00.250+02:00\") ?? DateTime.from_unix(0)\n    println(\"${t} ${t.nanosecond()} ${DateTime.from_unix(0)} ${t.unix()}\")"
        ),
        "2024-01-31T08:00:00.25Z 250000000 1970-01-01T00:00:00Z 1706688000"
    );
}

#[test]
fn calendar_parts_of_a_date() {
    let day = date("2024-12-30");
    assert_eq!(
        printed(&format!(
            "    let d = {day}\n    println(\"${{d.year()}} ${{d.month()}} ${{d.day()}} ${{d.weekday()}} ${{d.year_day()}} ${{d.iso_week()}}\")"
        )),
        "2024 12 30 1 365 (2025, 1)"
    );
}

#[test]
fn date_from_parts_of_a_day_the_month_lacks_is_none() {
    assert_eq!(
        printed(
            "    println(\"${Date.from_parts(2023, 2, 29)} ${Date.from_parts(2024, 2, 29)} ${Date.parse(\"2023-02-29\")}\")"
        ),
        "None Some(2024-02-29) None"
    );
}

#[test]
fn adding_a_month_to_the_31st_carries_over_into_the_next_month() {
    assert_eq!(
        printed(&format!(
            "    println(\"${{{}.add_months(1)}} ${{{}.add_months(1)}} ${{{}.add_years(1)}} ${{{}.add_days(-1)}}\")",
            date("2023-01-31"),
            date("2024-01-31"),
            date("2024-02-29"),
            date("2024-03-01")
        )),
        "2023-03-03 2024-03-02 2025-03-01 2024-02-29"
    );
}

#[test]
fn days_until_counts_backwards_too() {
    assert_eq!(
        printed(&format!(
            "    println(\"${{{}.days_until({})}} ${{{}.days_until({})}}\")",
            date("2024-01-01"),
            date("2025-01-01"),
            date("2024-03-01"),
            date("2024-02-01")
        )),
        "366 -29"
    );
}

#[test]
fn wall_clock_parts_follow_the_zone() {
    let t = at("2024-07-01T22:30:00Z");
    assert_eq!(
        printed(&format!(
            "    println(\"${{{t}.hour()}} ${{{t}.hour(berlin)}} ${{{t}.date(berlin)}} ${{berlin.offset({t})}} ${{berlin}}\")"
        )),
        "22 0 2024-07-02 2h0m0s Europe/Berlin"
    );
}

#[test]
fn zone_named_of_an_unknown_name_is_none() {
    assert_eq!(
        printed(
            "    println(\"${Zone.named(\"Mars/Olympus\")} ${Zone.named(\"europe/berlin\")}\")"
        ),
        "None Some(Europe/Berlin)"
    );
}

#[test]
fn a_wall_clock_time_skipped_by_summer_time_moves_forward() {
    assert_eq!(
        printed(&format!(
            "    let t = {}.at(2, 30, 0, berlin)\n    println(\"${{t}} ${{t.format(\"%H:%M %Z\", berlin)}}\")",
            date("2024-03-31")
        )),
        "2024-03-31T01:30:00Z 03:30 CEST"
    );
}

#[test]
fn a_wall_clock_time_shown_twice_is_the_earlier() {
    assert_eq!(
        printed(&format!(
            "    let t = {}.at(2, 30, 0, berlin)\n    println(\"${{t}} ${{t.format(\"%H:%M %Z\", berlin)}}\")",
            date("2024-10-27")
        )),
        "2024-10-27T00:30:00Z 02:30 CEST"
    );
}

#[test]
fn adding_a_day_across_summer_time_keeps_the_wall_clock() {
    let t = at("2024-03-30T11:00:00Z");
    assert_eq!(
        printed(&format!(
            "    println(\"${{{t}.add_days(1, berlin)}} ${{{t} + Duration.hours(24)}}\")"
        )),
        "2024-03-31T10:00:00Z 2024-03-31T11:00:00Z"
    );
}

#[test]
fn at_with_an_hour_past_23_is_a_run_time_error() {
    assert!(
        printed(&format!(
            "    println(\"${{{}.at(24, 0, 0)}}\")",
            date("2024-01-01")
        ))
        .contains("is not a time of day")
    );
}

#[test]
fn truncate_and_round_a_date_time() {
    let t = at("2024-01-31T10:44:30.5Z");
    assert_eq!(
        printed(&format!(
            "    println(\"${{{t}.truncate(Duration.hours(1))}} ${{{t}.round(Duration.minutes(15))}} ${{{t}.truncate(Duration.hours(24) * 7)}}\")"
        )),
        "2024-01-31T10:00:00Z 2024-01-31T10:45:00Z 2024-01-29T00:00:00Z"
    );
}

#[test]
fn format_with_a_layout() {
    let t = at("2024-01-05T14:07:09.123456789Z");
    assert_eq!(
        printed(&format!(
            "    println({t}.format(\"%a, %d %b %Y %H:%M:%S GMT\"))\n    println({t}.format(\"%A %B -%y %I:%M %p %3f %9f %j %u %V %G %z %:z %Z %%\", berlin))"
        )),
        "Fri, 05 Jan 2024 14:07:09 GMT\nFriday January -24 03:07 PM 123 123456789 005 5 01 2024 +0100 +01:00 CET %"
    );
}

#[test]
fn an_unknown_specifier_in_a_literal_layout_is_a_compile_error() {
    let source = "fn main() {\n    println(DateTime.from_unix(0).format(\"%Y-%q\"))\n}\n";
    assert!(
        first_error(source)
            .0
            .contains("`%q` in the layout `%Y-%q` is not a layout specifier")
    );
}

#[test]
fn an_unknown_specifier_in_a_layout_built_at_run_time_is_a_run_time_error() {
    assert!(
        printed("    let q = \"q\"\n    println(DateTime.from_unix(0).format(\"%Y-%${q}\"))")
            .contains("is not a layout specifier")
    );
}

#[test]
fn parse_with_a_layout_and_a_zone() {
    assert_eq!(
        printed(
            "    println(\"${DateTime.parse(\"Fri, 05 Jan 2024 14:07:09 GMT\", \"%a, %d %b %Y %H:%M:%S GMT\")}\")\n    println(\"${DateTime.parse(\"05.07.2024 09:30\", \"%d.%m.%Y %H:%M\", berlin)}\")\n    println(\"${DateTime.parse(\"2024-07-05 09:30 -0500\", \"%Y-%m-%d %H:%M %z\", berlin)}\")\n    println(\"${Date.parse(\"5/7/2024\", \"%d/%m/%Y\")}\")"
        ),
        "Some(2024-01-05T14:07:09Z)\nSome(2024-07-05T07:30:00Z)\nSome(2024-07-05T14:30:00Z)\nSome(2024-07-05)"
    );
}

#[test]
fn parse_of_text_that_does_not_fit_the_layout_is_none() {
    assert_eq!(
        printed(
            "    println(\"${DateTime.parse(\"05.07.2024\", \"%d.%m.%Y %H:%M\")} ${Date.parse(\"31.02.2024\", \"%d.%m.%Y\")}\")"
        ),
        "None None"
    );
}

#[test]
fn a_zone_abbreviation_cannot_be_read() {
    let source =
        "fn main() {\n    println(\"${DateTime.parse(\"10:00 CET\", \"%H:%M %Z\")}\")\n}\n";
    assert!(
        first_error(source)
            .0
            .contains("`%Z` in the layout `%H:%M %Z` cannot be read back")
    );
}

#[test]
fn time_values_travel_through_json() {
    let source = r#"use std/json::{Error}

pub struct Shift {
    pub day: Date,
    pub length: Duration,
    pub zone: Zone,
    pub starts: DateTime,
}

pub fn main() -> Result<(), Error> {
    let text = "{\"day\":\"2024-02-29\",\"length\":\"7h30m0s\",\"zone\":\"Europe/Berlin\",\"starts\":\"2024-02-29T07:00:00.5Z\"}"
    let shift: Shift = json::decode(text)?
    println(json::encode(shift))
    Ok(())
}
"#;
    assert_eq!(
        run_source(source),
        Ok(
            r#"{"day":"2024-02-29","length":"7h30m0s","zone":"Europe/Berlin","starts":"2024-02-29T07:00:00.5Z"}"#
                .into()
        )
    );
}

#[test]
fn json_with_an_unknown_zone_is_an_err() {
    let source = r#"use std/json::{Error}

pub struct Office { pub zone: Zone }

pub fn main() {
    let office: Result<Office, Error> = json::decode("{\"zone\":\"Mars/Olympus\"}")
    match office {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;
    assert!(
        run_source(source)
            .unwrap()
            .contains("unknown time zone `Mars/Olympus`")
    );
}

#[test]
fn time_values_travel_through_sql() {
    let source = r#"use std/sql::{Sql, Error}

pub struct Shift { pub day: Date, pub length: Duration, pub zone: Zone }
pub struct Total { pub total: Duration }

pub fn main() -> Result<(), Error> !Sql {
    let _ = Sql.execute("CREATE TABLE shift (day TEXT, length INTEGER, zone TEXT)")?
    let berlin = Zone.named("Europe/Berlin") ?? Zone.utc()
    let day = Date.from_parts(2024, 2, 29) ?? DateTime.from_unix(0).date()
    let _ = Sql.execute("INSERT INTO shift VALUES (?, ?, ?)", [day, Duration.hours(2), berlin])?
    let _ = Sql.execute("INSERT INTO shift VALUES (?, ?, ?)", [day, Duration.minutes(30), berlin])?
    let rows: List<Shift> = Sql.query("SELECT day, length, zone FROM shift")?
    for row in rows {
        println("${row.day} ${row.length} ${row.zone}")
    }
    let totals: List<Total> = Sql.query("SELECT SUM(length) AS total FROM shift")?
    println("${totals[0]?.total}")
    Ok(())
}
"#;
    assert_eq!(
        run_source(source),
        Ok("2024-02-29 2h0m0s Europe/Berlin\n2024-02-29 30m0s Europe/Berlin\nSome(2h30m0s)".into())
    );
}

#[test]
fn sql_date_in_another_shape_is_an_err() {
    let source = r#"use std/sql::{Sql, Error}

pub struct Shift { pub day: Date }

pub fn main() !Sql {
    let _ = Sql.execute("CREATE TABLE shift (day TEXT)")
    let _ = Sql.execute("INSERT INTO shift VALUES ('29.02.2024')")
    let rows: Result<List<Shift>, Error> = Sql.query("SELECT day FROM shift")
    match rows {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;
    assert!(
        run_source(source)
            .unwrap()
            .contains("cannot parse `29.02.2024` as Date")
    );
}

#[test]
fn monotonic_and_local_zone_of_the_clock_are_mocked() {
    let source = r#"use std/clock::{Clock}

fn took() -> Duration !Clock {
    let start = Clock.monotonic()
    Clock.sleep_ms(10)
    Clock.monotonic() - start
}

fn local_hour() -> Int !Clock {
    Clock.now().hour(Clock.local_zone())
}

test "clock" {
    var reads = 0
    let spent = mock Clock {
        monotonic() => {
            reads = reads + 1
            Duration.ms(reads * 250)
        },
        sleep_ms(_ms) => (),
    } in {
        took()
    }
    let hour = mock Clock {
        now() => DateTime.parse("2024-06-01T08:00:00Z") ?? DateTime.from_unix(0),
        local_zone() => Zone.named("America/New_York") ?? Zone.utc(),
    } in {
        local_hour()
    }
    println("${spent} ${hour}")
}
"#;
    assert_eq!(run_test_source(source), Ok("250ms 4".into()));
}

#[test]
fn monotonic_readings_never_go_back() {
    let source = r#"use std/clock::{Clock}

pub fn main() !Clock {
    let first = Clock.monotonic()
    let second = Clock.monotonic()
    println("${second >= first}")
}
"#;
    assert_eq!(run_source(source), Ok("true".into()));
}

#[test]
fn a_layout_reads_back_what_it_writes() {
    assert_eq!(
        printed(
            "    let t = DateTime.parse(\"2024-01-31T10:00:05.25Z\") ?? DateTime.from_unix(0)\n    let layout = \"%Y%m%d %H:%M:%S.%3f\"\n    println(\"${DateTime.parse(t.format(layout), layout) == Some(t)} ${Date.parse(\"20240705\", \"%Y%m%d\")}\")"
        ),
        "true Some(2024-07-05)"
    );
}

#[test]
fn compound_assignment_moves_a_time_and_scales_a_duration() {
    assert_eq!(
        printed(
            "    var t = DateTime.from_unix(0)\n    t += Duration.hours(1)\n    t -= Duration.minutes(15)\n    var d = Duration.minutes(1)\n    d *= 3\n    d /= 2\n    println(\"${t} ${d}\")"
        ),
        "1970-01-01T00:45:00Z 1m30s"
    );
}

#[test]
fn adding_a_month_to_a_date_time_keeps_the_wall_clock_of_the_zone() {
    let t = at("2024-01-31T08:30:00Z");
    assert_eq!(
        printed(&format!(
            "    println(\"${{{t}.add_months(1, berlin)}} ${{{t}.add_years(1, berlin)}} ${{{t}.add_months(2)}}\")"
        )),
        "2024-03-02T08:30:00Z 2025-01-31T08:30:00Z 2024-03-31T08:30:00Z"
    );
}

fn decode_message(type_name: &str, json: &str) -> String {
    let source = format!(
        r#"use std/json::{{Error}}

pub struct Holder {{ pub value: {type_name} }}

pub fn main() {{
    let holder: Result<Holder, Error> = json::decode("{{\"value\": {json}}}")
    match holder {{
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }}
}}
"#
    );
    run_source(&source).unwrap_or_else(|error| error)
}

#[test]
fn json_with_a_duration_without_unit_or_a_date_that_does_not_exist_is_an_err() {
    assert!(decode_message("Duration", r#"\"90\""#).contains("invalid Duration `90`"));
    assert!(decode_message("Date", r#"\"2023-02-29\""#).contains("invalid Date `2023-02-29`"));
}

#[test]
fn sql_stores_a_fraction_with_nine_digits_and_a_duration_cell_must_be_an_integer() {
    let source = r#"use std/sql::{Sql, Error}

pub struct Stored { pub at: String }
pub struct Spent { pub length: Duration }

pub fn main() !Sql {
    let _ = Sql.execute("CREATE TABLE t (at TEXT, length TEXT)")
    let at = DateTime.parse("2024-01-31T10:00:05.25Z") ?? DateTime.from_unix(0)
    let _ = Sql.execute("INSERT INTO t VALUES (?, '1h')", [at])
    let stored: Result<List<Stored>, Error> = Sql.query("SELECT at FROM t")
    match stored {
        Ok(rows) => println(rows[0]?.at ?? ""),
        Err(error) => println(error.message),
    }
    let spent: Result<List<Spent>, Error> = Sql.query("SELECT length FROM t")
    match spent {
        Ok(_) => println("ok"),
        Err(error) => println(error.message),
    }
}
"#;
    let printed = run_source(source).unwrap_or_else(|error| error);
    assert!(
        printed.starts_with("2024-01-31T10:00:05.250000000Z\n")
            && printed.contains("expected Duration SQL cell (an INTEGER of nanoseconds)"),
        "{printed}"
    );
}

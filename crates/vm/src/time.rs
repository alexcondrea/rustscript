//! The arithmetic behind `DateTime`, `Date`, `Duration` and `Zone`.
//!
//! A `DateTime` is an instant: nanoseconds since 1970-01-01T00:00:00Z. A
//! `Date` is a day of the proleptic Gregorian calendar: days since
//! 1970-01-01. A `Duration` is a signed number of nanoseconds. A `Zone` is a
//! named IANA time zone from the database bundled into the binary, so no
//! zoneinfo of the machine is read.

use std::sync::Arc;

pub const NANOS_PER_SECOND: i128 = 1_000_000_000;
const NANOS_PER_MINUTE: i128 = 60 * NANOS_PER_SECOND;
const NANOS_PER_HOUR: i128 = 60 * NANOS_PER_MINUTE;
const NANOS_PER_DAY: i128 = 24 * NANOS_PER_HOUR;

/// A named time zone.
#[derive(Debug, Clone)]
pub struct ZoneVal {
    pub name: String,
    tz: jiff::tz::TimeZone,
}

impl PartialEq for ZoneVal {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// The zone `name` (`Europe/Berlin`, `UTC`), case as the database writes it.
pub fn zone_named(name: &str) -> Option<Arc<ZoneVal>> {
    let tz = jiff::tz::TimeZone::get(name).ok()?;
    let name = tz.iana_name().unwrap_or(name).to_string();
    Some(Arc::new(ZoneVal { name, tz }))
}

pub fn utc_zone() -> Arc<ZoneVal> {
    Arc::new(ZoneVal {
        name: "UTC".to_string(),
        tz: jiff::tz::TimeZone::UTC,
    })
}

/// The zone the machine is set to, or UTC when it has none with a name.
pub fn system_zone() -> Arc<ZoneVal> {
    let tz = jiff::tz::TimeZone::system();
    match tz.iana_name() {
        Some(name) => Arc::new(ZoneVal {
            name: name.to_string(),
            tz,
        }),
        None => utc_zone(),
    }
}

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The days since 1970-01-01 of a valid calendar date, else `None`.
pub fn date_from_parts(year: i64, month: i64, day: i64) -> Option<i64> {
    let valid = (-1_000_000_000..=1_000_000_000).contains(&year)
        && (1..=12).contains(&month)
        && (1..=days_in_month(year, month)).contains(&day);
    valid.then(|| days_from_civil(year, month, day))
}

/// ISO weekday: Monday is 1, Sunday is 7.
pub fn weekday(days: i64) -> i64 {
    (days + 3).rem_euclid(7) + 1
}

pub fn year_day(days: i64) -> i64 {
    let (year, _, _) = civil_from_days(days);
    days - days_from_civil(year, 1, 1) + 1
}

/// The ISO 8601 week-numbering year and week (1 to 53) of a day.
pub fn iso_week(days: i64) -> (i64, i64) {
    let thursday = days - weekday(days) + 4;
    let (year, _, _) = civil_from_days(thursday);
    (year, (thursday - days_from_civil(year, 1, 1)) / 7 + 1)
}

/// `months` later; a day the target month does not have carries over into
/// the next month, so January 31 plus one month is March 2 or 3.
pub fn add_months(days: i64, months: i64) -> Result<i64, String> {
    let (year, month, day) = civil_from_days(days);
    let total = year
        .checked_mul(12)
        .and_then(|m| m.checked_add(month - 1))
        .and_then(|m| m.checked_add(months))
        .filter(|m| m.unsigned_abs() < 12_000_000_000)
        .ok_or("Date overflow in month arithmetic")?;
    let (year, month) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    Ok(days_from_civil(year, month, 1) + day - 1)
}

pub fn add_days(days: i64, count: i64) -> Result<i64, String> {
    days.checked_add(count)
        .filter(|d| d.unsigned_abs() < 365_000_000_000)
        .ok_or_else(|| "Date overflow in day arithmetic".to_string())
}

/// A moment as a clock on the wall of a zone shows it.
#[derive(Debug, Clone)]
pub struct Local {
    pub days: i64,
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub nanosecond: i64,
    /// Seconds east of UTC.
    pub offset: i64,
    pub abbreviation: String,
}

const OUTSIDE_ZONE_RULES: &str =
    "a time zone has rules only for the years -9999 to 9999; use the zone `UTC` outside them";

fn offset_at(instant: i128, zone: Option<&ZoneVal>) -> Result<(i64, String), String> {
    let Some(zone) = zone.filter(|z| z.name != "UTC") else {
        return Ok((0, "UTC".to_string()));
    };
    let seconds = i64::try_from(instant.div_euclid(NANOS_PER_SECOND))
        .map_err(|_| OUTSIDE_ZONE_RULES.to_string())?;
    let timestamp =
        jiff::Timestamp::from_second(seconds).map_err(|_| OUTSIDE_ZONE_RULES.to_string())?;
    let info = zone.tz.to_offset_info(timestamp);
    Ok((
        i64::from(info.offset().seconds()),
        info.abbreviation().to_string(),
    ))
}

pub fn local(instant: i128, zone: Option<&ZoneVal>) -> Result<Local, String> {
    let (offset, abbreviation) = offset_at(instant, zone)?;
    let shifted = instant + i128::from(offset) * NANOS_PER_SECOND;
    let days = i64::try_from(shifted.div_euclid(NANOS_PER_DAY))
        .ok()
        .filter(|d| d.unsigned_abs() < 365_000_000_000)
        .ok_or("DateTime is too far from 1970 for a calendar date")?;
    let rem = shifted.rem_euclid(NANOS_PER_DAY) as i64;
    let (year, month, day) = civil_from_days(days);
    Ok(Local {
        days,
        year,
        month,
        day,
        hour: rem / 3_600_000_000_000,
        minute: rem / 60_000_000_000 % 60,
        second: rem / 1_000_000_000 % 60,
        nanosecond: rem % 1_000_000_000,
        offset,
        abbreviation,
    })
}

/// The instant at which the wall clock of `zone` shows the time of day on
/// date `days`. A time the clock skips (the hour lost when summer time
/// starts) is read with the offset before the change, which moves it
/// forward by the length of the gap; a time the clock shows twice (the hour
/// repeated when summer time ends) is the earlier of the two.
pub fn from_local(
    days: i64,
    hour: i64,
    minute: i64,
    second: i64,
    nanosecond: i64,
    zone: Option<&ZoneVal>,
) -> Result<i128, String> {
    let wall = i128::from(days) * NANOS_PER_DAY
        + i128::from(hour) * NANOS_PER_HOUR
        + i128::from(minute) * NANOS_PER_MINUTE
        + i128::from(second) * NANOS_PER_SECOND
        + i128::from(nanosecond);
    let Some(zone) = zone.filter(|z| z.name != "UTC") else {
        return Ok(wall);
    };
    let (year, month, day) = civil_from_days(days);
    let civil = i16::try_from(year)
        .ok()
        .and_then(|year| {
            jiff::civil::DateTime::new(
                year,
                month as i8,
                day as i8,
                hour as i8,
                minute as i8,
                second as i8,
                0,
            )
            .ok()
        })
        .ok_or_else(|| OUTSIDE_ZONE_RULES.to_string())?;
    let timestamp = zone
        .tz
        .to_ambiguous_timestamp(civil)
        .compatible()
        .map_err(|_| OUTSIDE_ZONE_RULES.to_string())?;
    Ok(timestamp.as_nanosecond() + i128::from(nanosecond))
}

/// Whole units of `unit` since 0001-01-01T00:00:00Z, so that a week starts
/// on a Monday.
fn zero_time() -> i128 {
    i128::from(days_from_civil(1, 1, 1)) * NANOS_PER_DAY
}

/// `instant` rounded down to a multiple of `unit`; a `unit` of zero or less
/// leaves it as it is.
pub fn truncate_instant(instant: i128, unit: i64) -> i128 {
    if unit <= 0 {
        return instant;
    }
    let since = instant - zero_time();
    instant - since.rem_euclid(i128::from(unit))
}

/// `instant` rounded to the nearest multiple of `unit`, halves up.
pub fn round_instant(instant: i128, unit: i64) -> i128 {
    if unit <= 0 {
        return instant;
    }
    let unit = i128::from(unit);
    let down = truncate_instant(instant, unit as i64);
    if (instant - down) * 2 >= unit {
        down + unit
    } else {
        down
    }
}

/// `d` rounded toward zero to a multiple of `unit`.
pub fn truncate_duration(d: i64, unit: i64) -> i64 {
    if unit <= 0 {
        return d;
    }
    d - d % unit
}

/// `d` rounded to the nearest multiple of `unit`, halves away from zero.
pub fn round_duration(d: i64, unit: i64) -> Result<i64, String> {
    if unit <= 0 {
        return Ok(d);
    }
    let rem = d % unit;
    let toward_zero = d - rem;
    if rem.unsigned_abs() * 2 < unit.unsigned_abs() {
        return Ok(toward_zero);
    }
    let away = if d < 0 {
        toward_zero.checked_sub(unit)
    } else {
        toward_zero.checked_add(unit)
    };
    away.ok_or_else(|| "Duration overflow in `round`".to_string())
}

/// `1h30m0s`, `1.5s`, `250ms`, `0s`.
pub fn format_duration(d: i64) -> String {
    if d == 0 {
        return "0s".to_string();
    }
    let sign = if d < 0 { "-" } else { "" };
    let n = u128::from(d.unsigned_abs());
    let body = if n < 1_000 {
        format!("{n}ns")
    } else if n < 1_000_000 {
        format!("{}µs", decimal(n, 1_000, 3))
    } else if n < 1_000_000_000 {
        format!("{}ms", decimal(n, 1_000_000, 6))
    } else {
        let hours = n / 3_600_000_000_000;
        let minutes = n / 60_000_000_000 % 60;
        let seconds = n % 60_000_000_000;
        let mut out = String::new();
        if hours > 0 {
            out.push_str(&format!("{hours}h"));
        }
        if hours > 0 || minutes > 0 {
            out.push_str(&format!("{minutes}m"));
        }
        out.push_str(&format!("{}s", decimal(seconds, 1_000_000_000, 9)));
        out
    };
    format!("{sign}{body}")
}

fn decimal(n: u128, scale: u128, digits: usize) -> String {
    let whole = n / scale;
    let fraction = n % scale;
    if fraction == 0 {
        return whole.to_string();
    }
    let fraction = format!("{fraction:0digits$}");
    format!("{whole}.{}", fraction.trim_end_matches('0'))
}

/// A duration as `format_duration` writes it: a sign, then one or more
/// numbers with a unit (`h`, `m`, `s`, `ms`, `us` or `µs`, `ns`), such as
/// `1h30m`, `-1.5h`, `300ms`; a bare `0` is zero.
pub fn parse_duration(text: &str) -> Option<i64> {
    let text = text.trim();
    let (negative, mut rest) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    if rest == "0" {
        return Some(0);
    }
    if rest.is_empty() {
        return None;
    }
    let mut total: i128 = 0;
    while !rest.is_empty() {
        let whole_len = rest.bytes().take_while(u8::is_ascii_digit).count();
        let whole = &rest[..whole_len];
        rest = &rest[whole_len..];
        let mut fraction = "";
        if let Some(after) = rest.strip_prefix('.') {
            let len = after.bytes().take_while(u8::is_ascii_digit).count();
            fraction = &after[..len];
            rest = &after[len..];
        }
        if whole.is_empty() && fraction.is_empty() {
            return None;
        }
        let unit_len = rest
            .char_indices()
            .find(|(_, c)| c.is_ascii_digit() || *c == '.')
            .map_or(rest.len(), |(at, _)| at);
        let unit: i128 = match &rest[..unit_len] {
            "ns" => 1,
            "us" | "µs" | "μs" => 1_000,
            "ms" => 1_000_000,
            "s" => NANOS_PER_SECOND,
            "m" => NANOS_PER_MINUTE,
            "h" => NANOS_PER_HOUR,
            _ => return None,
        };
        rest = &rest[unit_len..];
        let whole: i128 = if whole.is_empty() {
            0
        } else {
            whole.parse().ok()?
        };
        total = total.checked_add(whole.checked_mul(unit)?)?;
        let mut scale = unit;
        for digit in fraction.bytes() {
            scale /= 10;
            total += i128::from(digit - b'0') * scale;
        }
        if total > i128::from(i64::MAX) + 1 {
            return None;
        }
    }
    let signed = if negative { -total } else { total };
    i64::try_from(signed).ok()
}

/// `2024-01-31T08:00:00Z`, with the fraction of a second when there is one
/// (`2024-01-31T08:00:00.25Z`).
pub fn format_iso(instant: i128) -> String {
    let days = instant.div_euclid(NANOS_PER_DAY);
    let rem = instant.rem_euclid(NANOS_PER_DAY) as i64;
    let (year, month, day) = civil_from_days(days as i64);
    let hour = rem / 3_600_000_000_000;
    let minute = rem / 60_000_000_000 % 60;
    let second = rem / 1_000_000_000 % 60;
    let nanos = rem % 1_000_000_000;
    let fraction = if nanos == 0 {
        String::new()
    } else {
        format!(".{}", format!("{nanos:09}").trim_end_matches('0'))
    };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{fraction}Z")
}

/// `format_iso` for an SQL cell: a fraction of a second always has nine
/// digits, so that two times within one second sort as text.
pub fn format_iso_for_sql(instant: i128) -> String {
    let text = format_iso(instant);
    match text.split_once('.') {
        Some((whole, fraction)) => {
            let digits = fraction.trim_end_matches('Z');
            format!("{whole}.{digits:0<9}Z")
        }
        None => text,
    }
}

pub fn format_date(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// An RFC 3339 time with `Z` or an offset (`+02:00`, subtracted to give
/// UTC), with an optional fraction of a second.
pub fn parse_iso(raw: &str) -> Option<i128> {
    let trimmed = raw.trim();
    let (s, offset) = match trimmed.strip_suffix('Z') {
        Some(rest) => (rest, 0),
        None => {
            let time_at = trimmed.find('T')?;
            let sign_at = trimmed[time_at..].rfind(['+', '-'])? + time_at;
            let (rest, written) = trimmed.split_at(sign_at);
            let (sign, digits) = written.split_at(1);
            let (hours, minutes) = digits.split_once(':')?;
            if hours.len() != 2 || minutes.len() != 2 {
                return None;
            }
            let (hours, minutes): (i64, i64) = (hours.parse().ok()?, minutes.parse().ok()?);
            if hours > 23 || minutes > 59 {
                return None;
            }
            let seconds = hours * 3600 + minutes * 60;
            (rest, if sign == "-" { -seconds } else { seconds })
        }
    };
    let (date_s, time_s) = s.split_once('T')?;
    let mut dp = date_s.split('-');
    let year: i64 = dp.next()?.parse().ok()?;
    let month: i64 = dp.next()?.parse().ok()?;
    let day: i64 = dp.next()?.parse().ok()?;
    let mut tp = time_s.split(':');
    let hour: i64 = tp.next()?.parse().ok()?;
    let min: i64 = tp.next()?.parse().ok()?;
    let written = tp.next()?;
    let (sec_str, fraction) = written.split_once('.').unwrap_or((written, ""));
    let sec: i64 = sec_str.parse().ok()?;
    let nanos = parse_fraction(fraction)?;
    let days = days_from_civil(year, month, day);
    Some(
        i128::from(days) * NANOS_PER_DAY
            + i128::from(hour * 3600 + min * 60 + sec - offset) * NANOS_PER_SECOND
            + i128::from(nanos),
    )
}

/// The digits after the point of a second as nanoseconds; beyond nine
/// digits they are cut off.
pub fn parse_fraction(digits: &str) -> Option<i64> {
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut nanos = 0;
    for (index, digit) in digits.bytes().take(9).enumerate() {
        nanos += i64::from(digit - b'0') * 10_i64.pow(8 - index as u32);
    }
    Some(nanos)
}

const WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// One part of a layout.
#[derive(Debug, Clone, PartialEq)]
enum Spec {
    Text(char),
    Year,
    ShortYear,
    Month,
    Day,
    YearDay,
    Hour,
    Hour12,
    Minute,
    Second,
    AmPm,
    Fraction(usize),
    ShortWeekday,
    Weekday,
    ShortMonthName,
    MonthName,
    IsoWeekday,
    IsoWeek,
    IsoYear,
    Offset,
    OffsetColon,
    Abbreviation,
}

fn read_layout(layout: &str) -> Result<Vec<Spec>, String> {
    if let Some(problem) = rsc_diagnostics::layout_problem(layout, false) {
        return Err(problem);
    }
    let mut specs = Vec::new();
    let mut chars = layout.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            specs.push(Spec::Text(c));
            continue;
        }
        let spec = match chars.next() {
            Some('%') => Spec::Text('%'),
            Some('Y') => Spec::Year,
            Some('y') => Spec::ShortYear,
            Some('m') => Spec::Month,
            Some('d') => Spec::Day,
            Some('j') => Spec::YearDay,
            Some('H') => Spec::Hour,
            Some('I') => Spec::Hour12,
            Some('M') => Spec::Minute,
            Some('S') => Spec::Second,
            Some('p') => Spec::AmPm,
            Some('a') => Spec::ShortWeekday,
            Some('A') => Spec::Weekday,
            Some('b') => Spec::ShortMonthName,
            Some('B') => Spec::MonthName,
            Some('u') => Spec::IsoWeekday,
            Some('V') => Spec::IsoWeek,
            Some('G') => Spec::IsoYear,
            Some('z') => Spec::Offset,
            Some('Z') => Spec::Abbreviation,
            Some(':') if chars.next() == Some('z') => Spec::OffsetColon,
            Some(digit @ ('3' | '6' | '9')) if chars.next() == Some('f') => {
                Spec::Fraction(digit as usize - '0' as usize)
            }
            Some(other) => {
                return Err(format!(
                    "`%{other}` in the layout `{layout}` is not a layout specifier; {}",
                    rsc_diagnostics::LAYOUT_HELP
                ));
            }
            None => {
                return Err(format!(
                    "the layout `{layout}` ends with a lone `%`; write `%%` for a percent sign"
                ));
            }
        };
        specs.push(spec);
    }
    Ok(specs)
}

fn offset_text(offset: i64, colon: bool) -> String {
    let sign = if offset < 0 { '-' } else { '+' };
    let minutes = offset.abs() / 60;
    let separator = if colon { ":" } else { "" };
    format!("{sign}{:02}{separator}{:02}", minutes / 60, minutes % 60)
}

/// `local` written in `layout`.
pub fn format_layout(local: &Local, layout: &str) -> Result<String, String> {
    let mut out = String::new();
    for spec in read_layout(layout)? {
        let weekday = weekday(local.days) as usize;
        match spec {
            Spec::Text(c) => out.push(c),
            Spec::Year => out.push_str(&format!("{:04}", local.year)),
            Spec::ShortYear => out.push_str(&format!("{:02}", local.year.rem_euclid(100))),
            Spec::Month => out.push_str(&format!("{:02}", local.month)),
            Spec::Day => out.push_str(&format!("{:02}", local.day)),
            Spec::YearDay => out.push_str(&format!("{:03}", year_day(local.days))),
            Spec::Hour => out.push_str(&format!("{:02}", local.hour)),
            Spec::Hour12 => out.push_str(&format!("{:02}", (local.hour + 11) % 12 + 1)),
            Spec::Minute => out.push_str(&format!("{:02}", local.minute)),
            Spec::Second => out.push_str(&format!("{:02}", local.second)),
            Spec::AmPm => out.push_str(if local.hour < 12 { "AM" } else { "PM" }),
            Spec::Fraction(digits) => {
                let nanos = format!("{:09}", local.nanosecond);
                out.push_str(&nanos[..digits]);
            }
            Spec::ShortWeekday => out.push_str(&WEEKDAYS[weekday - 1][..3]),
            Spec::Weekday => out.push_str(WEEKDAYS[weekday - 1]),
            Spec::ShortMonthName => out.push_str(&MONTHS[local.month as usize - 1][..3]),
            Spec::MonthName => out.push_str(MONTHS[local.month as usize - 1]),
            Spec::IsoWeekday => out.push_str(&weekday.to_string()),
            Spec::IsoWeek => out.push_str(&format!("{:02}", iso_week(local.days).1)),
            Spec::IsoYear => out.push_str(&format!("{:04}", iso_week(local.days).0)),
            Spec::Offset => out.push_str(&offset_text(local.offset, false)),
            Spec::OffsetColon => out.push_str(&offset_text(local.offset, true)),
            Spec::Abbreviation => out.push_str(&local.abbreviation),
        }
    }
    Ok(out)
}

/// What a text read with a layout says.
#[derive(Debug, Default)]
pub struct Parsed {
    pub days: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub nanosecond: i64,
    /// Seconds east of UTC, when the text has an offset.
    pub offset: Option<i64>,
}

fn take_number(text: &mut &str, min: usize, max: usize) -> Option<i64> {
    let signed = text.starts_with(['-', '+']);
    let start = usize::from(signed);
    let len = text[start..]
        .bytes()
        .take(max)
        .take_while(u8::is_ascii_digit)
        .count();
    if len < min {
        return None;
    }
    let (number, rest) = text.split_at(start + len);
    *text = rest;
    number.parse().ok()
}

fn take_name(text: &mut &str, names: &[&str], short: bool) -> Option<i64> {
    for (index, name) in names.iter().enumerate() {
        let name = if short { &name[..3] } else { name };
        if text.len() >= name.len() && text[..name.len()].eq_ignore_ascii_case(name) {
            *text = &text[name.len()..];
            return Some(index as i64 + 1);
        }
    }
    None
}

/// `text` read with `layout`, `Ok(None)` when it does not match. A layout
/// without a year, month or day reads the date as 1970-01-01.
pub fn parse_layout(text: &str, layout: &str) -> Result<Option<Parsed>, String> {
    let specs = read_layout(layout)?;
    Ok(parse_specs(text.trim(), &specs))
}

fn parse_specs(mut text: &str, specs: &[Spec]) -> Option<Parsed> {
    let (mut year, mut month, mut day) = (1970, 1, 1);
    let mut parsed = Parsed::default();
    let mut pm: Option<bool> = None;
    let mut hour12 = None;
    for (index, spec) in specs.iter().enumerate() {
        let rest = &mut text;
        match spec {
            Spec::Text(c) => {
                *rest = rest.strip_prefix(*c)?;
            }
            Spec::Year => {
                let digits = if rest.starts_with(['-', '+']) { 10 } else { 4 };
                year = take_number(rest, 4, digits)?;
            }
            Spec::ShortYear => {
                let short = take_number(rest, 2, 2)?;
                year = if short < 69 {
                    2000 + short
                } else {
                    1900 + short
                };
            }
            Spec::Month => month = take_number(rest, 1, 2)?,
            Spec::Day => day = take_number(rest, 1, 2)?,
            Spec::Hour => parsed.hour = take_number(rest, 1, 2)?,
            Spec::Hour12 => hour12 = Some(take_number(rest, 1, 2)?),
            Spec::Minute => parsed.minute = take_number(rest, 1, 2)?,
            Spec::Second => {
                parsed.second = take_number(rest, 1, 2)?;
                let fraction_follows = specs.get(index + 1) == Some(&Spec::Text('.'));
                if let Some(after) = rest.strip_prefix('.').filter(|_| !fraction_follows) {
                    let len = after.bytes().take_while(u8::is_ascii_digit).count();
                    parsed.nanosecond = parse_fraction(&after[..len])?;
                    *rest = &after[len..];
                }
            }
            Spec::Fraction(digits) => {
                let part = rest.get(..*digits)?;
                parsed.nanosecond = parse_fraction(part)?;
                *rest = &rest[*digits..];
            }
            Spec::AmPm => {
                pm = Some(match rest.get(..2)?.to_ascii_uppercase().as_str() {
                    "AM" => false,
                    "PM" => true,
                    _ => return None,
                });
                *rest = &rest[2..];
            }
            Spec::ShortWeekday => {
                take_name(rest, &WEEKDAYS, true)?;
            }
            Spec::Weekday => {
                take_name(rest, &WEEKDAYS, false)?;
            }
            Spec::ShortMonthName => month = take_name(rest, &MONTHS, true)?,
            Spec::MonthName => month = take_name(rest, &MONTHS, false)?,
            Spec::Offset | Spec::OffsetColon => {
                if let Some(after) = rest.strip_prefix('Z') {
                    *rest = after;
                    parsed.offset = Some(0);
                    continue;
                }
                let sign = match rest.as_bytes().first()? {
                    b'+' => 1,
                    b'-' => -1,
                    _ => return None,
                };
                *rest = &rest[1..];
                let hours = take_number(rest, 2, 2)?;
                if *spec == Spec::OffsetColon {
                    *rest = rest.strip_prefix(':')?;
                }
                let minutes = take_number(rest, 2, 2)?;
                if hours > 23 || minutes > 59 {
                    return None;
                }
                parsed.offset = Some(sign * (hours * 3600 + minutes * 60));
            }
            Spec::YearDay
            | Spec::IsoWeekday
            | Spec::IsoWeek
            | Spec::IsoYear
            | Spec::Abbreviation => return None,
        }
    }
    if !text.is_empty() {
        return None;
    }
    if let Some(hour) = hour12 {
        if !(1..=12).contains(&hour) {
            return None;
        }
        parsed.hour = hour % 12 + if pm == Some(true) { 12 } else { 0 };
    }
    let valid_time = (0..24).contains(&parsed.hour)
        && (0..60).contains(&parsed.minute)
        && (0..60).contains(&parsed.second);
    parsed.days = date_from_parts(year, month, day).filter(|_| valid_time)?;
    Some(parsed)
}

/// The specifiers a text cannot be read with: they repeat what the date
/// says or name a zone ambiguously.
pub fn check_parse_layout(layout: &str) -> Result<(), String> {
    rsc_diagnostics::layout_problem(layout, true).map_or(Ok(()), Err)
}

use crate::Value;

/// The nanoseconds of one unit of a `Duration` constructor.
pub(crate) fn duration_unit(unit: &str) -> i64 {
    match unit {
        "hours" => 3_600_000_000_000,
        "minutes" => 60_000_000_000,
        "seconds" => 1_000_000_000,
        "ms" => 1_000_000,
        "micros" => 1_000,
        _ => 1,
    }
}

const DATE_TIME_METHODS: &[&str] = &[
    "add_days",
    "add_months",
    "add_years",
    "date",
    "format",
    "hour",
    "minute",
    "nanosecond",
    "round",
    "second",
    "truncate",
];
const DATE_METHODS: &[&str] = &[
    "add_days",
    "add_months",
    "add_years",
    "at",
    "day",
    "days_until",
    "format",
    "iso_week",
    "month",
    "weekday",
    "year",
    "year_day",
];
const DURATION_METHODS: &[&str] = &[
    "abs", "hours", "micros", "minutes", "ms", "nanos", "round", "seconds", "truncate",
];
const ZONE_METHODS: &[&str] = &["offset"];

pub(crate) fn is_time_method(recv: &Value, method: &str) -> bool {
    let methods = match recv {
        Value::DateTime(_) => DATE_TIME_METHODS,
        Value::Date(_) => DATE_METHODS,
        Value::Duration(_) => DURATION_METHODS,
        Value::Zone(_) => ZONE_METHODS,
        _ => return false,
    };
    methods.contains(&method)
}

/// The zone passed at `index`, or `None` for UTC when it is left out.
fn zone_arg(args: &[Value], index: usize) -> Option<&ZoneVal> {
    match args.get(index) {
        Some(Value::Zone(zone)) => Some(zone),
        _ => None,
    }
}

fn int_arg(args: &[Value], index: usize, method: &str) -> Result<i64, String> {
    match args.get(index) {
        Some(Value::Int(n)) => Ok(*n),
        _ => Err(format!("`{method}` expects an `Int`")),
    }
}

fn duration_arg(args: &[Value], index: usize, method: &str) -> Result<i64, String> {
    match args.get(index) {
        Some(Value::Duration(d)) => Ok(*d),
        _ => Err(format!("`{method}` expects a `Duration`")),
    }
}

fn string_arg<'a>(args: &'a [Value], index: usize, method: &str) -> Result<&'a str, String> {
    match args.get(index) {
        Some(Value::String(s)) => Ok(s.as_str()),
        _ => Err(format!("`{method}` expects a `String`")),
    }
}

fn text(value: String) -> Value {
    Value::String(Arc::new(value))
}

fn local_date(days: i64) -> Local {
    let (year, month, day) = civil_from_days(days);
    Local {
        days,
        year,
        month,
        day,
        hour: 0,
        minute: 0,
        second: 0,
        nanosecond: 0,
        offset: 0,
        abbreviation: "UTC".to_string(),
    }
}

fn shift_date(days: i64, method: &str, count: i64) -> Result<i64, String> {
    match method {
        "add_years" => add_months(
            days,
            count
                .checked_mul(12)
                .ok_or("Date overflow in `add_years`")?,
        ),
        "add_months" => add_months(days, count),
        _ => add_days(days, count),
    }
}

pub(crate) fn time_method(recv: &Value, method: &str, args: &[Value]) -> Result<Value, String> {
    match (recv, method) {
        (Value::DateTime(ts), "hour" | "minute" | "second") => {
            let local = local(*ts, zone_arg(args, 0))?;
            Ok(Value::Int(match method {
                "hour" => local.hour,
                "minute" => local.minute,
                _ => local.second,
            }))
        }
        (Value::DateTime(ts), "nanosecond") => {
            Ok(Value::Int(ts.rem_euclid(NANOS_PER_SECOND) as i64))
        }
        (Value::DateTime(ts), "date") => Ok(Value::Date(local(*ts, zone_arg(args, 0))?.days)),
        (Value::DateTime(ts), "add_years" | "add_months" | "add_days") => {
            let zone = zone_arg(args, 1);
            let wall = local(*ts, zone)?;
            let days = shift_date(wall.days, method, int_arg(args, 0, method)?)?;
            from_local(
                days,
                wall.hour,
                wall.minute,
                wall.second,
                wall.nanosecond,
                zone,
            )
            .map(Value::DateTime)
        }
        (Value::DateTime(ts), "truncate") => Ok(Value::DateTime(truncate_instant(
            *ts,
            duration_arg(args, 0, method)?,
        ))),
        (Value::DateTime(ts), "round") => Ok(Value::DateTime(round_instant(
            *ts,
            duration_arg(args, 0, method)?,
        ))),
        (Value::DateTime(ts), "format") => {
            let local = local(*ts, zone_arg(args, 1))?;
            format_layout(&local, string_arg(args, 0, method)?).map(text)
        }

        (Value::Date(days), "year" | "month" | "day") => {
            let (year, month, day) = civil_from_days(*days);
            Ok(Value::Int(match method {
                "year" => year,
                "month" => month,
                _ => day,
            }))
        }
        (Value::Date(days), "weekday") => Ok(Value::Int(weekday(*days))),
        (Value::Date(days), "year_day") => Ok(Value::Int(year_day(*days))),
        (Value::Date(days), "iso_week") => {
            let (year, week) = iso_week(*days);
            Ok(Value::Tuple(Arc::new(vec![
                Value::Int(year),
                Value::Int(week),
            ])))
        }
        (Value::Date(days), "add_years" | "add_months" | "add_days") => {
            shift_date(*days, method, int_arg(args, 0, method)?).map(Value::Date)
        }
        (Value::Date(days), "days_until") => match args.first() {
            Some(Value::Date(other)) => Ok(Value::Int(other - days)),
            _ => Err("`days_until` expects a `Date`".into()),
        },
        (Value::Date(days), "at") => {
            let hour = int_arg(args, 0, method)?;
            let minute = int_arg(args, 1, method)?;
            let second = int_arg(args, 2, method)?;
            if !(0..24).contains(&hour) || !(0..60).contains(&minute) || !(0..60).contains(&second)
            {
                return Err(format!(
                    "`at({hour}, {minute}, {second})` is not a time of day; the hour runs from 0 to 23, minute and second from 0 to 59"
                ));
            }
            from_local(*days, hour, minute, second, 0, zone_arg(args, 3)).map(Value::DateTime)
        }
        (Value::Date(days), "format") => {
            format_layout(&local_date(*days), string_arg(args, 0, method)?).map(text)
        }

        (Value::Duration(d), "abs") => d
            .checked_abs()
            .map(Value::Duration)
            .ok_or_else(|| "Duration overflow in `abs`".to_string()),
        (Value::Duration(d), "truncate") => Ok(Value::Duration(truncate_duration(
            *d,
            duration_arg(args, 0, method)?,
        ))),
        (Value::Duration(d), "round") => {
            round_duration(*d, duration_arg(args, 0, method)?).map(Value::Duration)
        }
        (Value::Duration(d), unit) => Ok(Value::Int(d / duration_unit(unit))),

        (Value::Zone(zone), "offset") => match args.first() {
            Some(Value::DateTime(ts)) => {
                let (offset, _) = offset_at(*ts, Some(zone))?;
                Ok(Value::Duration(offset * 1_000_000_000))
            }
            _ => Err("`offset` expects a `DateTime`".into()),
        },
        _ => Err(format!("unknown method `{method}`")),
    }
}

/// `DateTime.parse(text)` reads RFC 3339; with a layout, the text is read
/// with it and, when it has no offset, as a wall clock time of the zone.
pub(crate) fn parse_date_time(args: &[Value]) -> Result<Value, String> {
    let text = string_arg(args, 0, "DateTime.parse")?;
    let Some(Value::String(layout)) = args.get(1) else {
        return Ok(Value::Option(
            parse_iso(text).map(|ts| Box::new(Value::DateTime(ts))),
        ));
    };
    check_parse_layout(layout)?;
    let Some(parsed) = parse_layout(text, layout)? else {
        return Ok(Value::Option(None));
    };
    let instant = match parsed.offset {
        Some(offset) => Ok(i128::from(parsed.days) * 86_400 * NANOS_PER_SECOND
            + i128::from(parsed.hour * 3600 + parsed.minute * 60 + parsed.second - offset)
                * NANOS_PER_SECOND
            + i128::from(parsed.nanosecond)),
        None => from_local(
            parsed.days,
            parsed.hour,
            parsed.minute,
            parsed.second,
            parsed.nanosecond,
            zone_arg(args, 2),
        ),
    };
    Ok(Value::Option(
        instant.ok().map(|ts| Box::new(Value::DateTime(ts))),
    ))
}

/// `Date.parse(text)` reads `2024-01-31`; with a layout, the text is read
/// with it.
pub(crate) fn parse_date(args: &[Value]) -> Result<Value, String> {
    let text = string_arg(args, 0, "Date.parse")?;
    let layout = match args.get(1) {
        Some(Value::String(layout)) => layout.as_str(),
        _ => "%Y-%m-%d",
    };
    check_parse_layout(layout)?;
    Ok(Value::Option(
        parse_layout(text, layout)?.map(|parsed| Box::new(Value::Date(parsed.days))),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn days(year: i64, month: i64, day: i64) -> i64 {
        days_from_civil(year, month, day)
    }

    #[test]
    fn duration_text_is_read_back_as_the_same_duration() {
        for nanos in [
            0,
            1,
            1_500,
            2_500_000,
            1_500_000_000,
            5_400_000_000_000,
            -90_000_000_000,
        ] {
            assert_eq!(parse_duration(&format_duration(nanos)), Some(nanos));
        }
    }

    #[test]
    fn duration_text_shows_hours_minutes_and_seconds() {
        assert_eq!(format_duration(5_400_000_000_000), "1h30m0s");
        assert_eq!(format_duration(61_500_000_000), "1m1.5s");
        assert_eq!(parse_duration("1.5h"), Some(5_400_000_000_000));
        assert_eq!(parse_duration("1h-30m"), None);
    }

    #[test]
    fn iso_week_of_the_first_days_of_a_year_can_belong_to_the_year_before() {
        assert_eq!(iso_week(days(2021, 1, 3)), (2020, 53));
        assert_eq!(iso_week(days(2024, 12, 30)), (2025, 1));
    }

    #[test]
    fn day_one_of_the_calendar_is_a_monday() {
        assert_eq!(weekday(days(1, 1, 1)), 1);
    }
}

//! `rsc test --fuzz <text> [--fuzz-time 10s] [--fuzz-seed N]`: the one
//! test whose name contains the text and that calls `fuzz` tries inputs
//! made from its seeds until the time is up or one fails.

use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime};

use rsc_vm::FuzzSettings;

use crate::{SqlState, load_executable};

const DEFAULT_TIME: Duration = Duration::from_secs(10);

/// The `--fuzz*` options of `rsc test`, as read so far.
#[derive(Default)]
pub(crate) struct FuzzOptions {
    text: Option<String>,
    time: Option<Duration>,
    seed: Option<u64>,
}

/// A fuzz run asked for on the command line.
pub(crate) struct FuzzRun {
    text: String,
    time: Duration,
    seed: Option<u64>,
}

impl FuzzOptions {
    /// Reads `arg` and its value when it is one of the `--fuzz*` options;
    /// `false` for any other argument.
    pub(crate) fn read<'a>(
        &mut self,
        arg: &str,
        rest: &mut impl Iterator<Item = &'a String>,
    ) -> Result<bool, String> {
        match arg {
            "--fuzz" => {
                let text = rest.next().ok_or(
                    "`--fuzz` needs a part of the name of a test that calls `fuzz`, as in `rsc test --fuzz parse`",
                )?;
                self.text = Some(text.clone());
            }
            "--fuzz-time" => {
                let time = rest
                    .next()
                    .ok_or("`--fuzz-time` needs a time, as in `--fuzz-time 30s`")?;
                self.time = Some(parse_time(time)?);
            }
            "--fuzz-seed" => {
                let seed = rest
                    .next()
                    .ok_or("`--fuzz-seed` needs a number, as in `--fuzz-seed 42`")?;
                self.seed = Some(seed.parse().map_err(|_| {
                    format!("`--fuzz-seed` takes a whole number from 0 up, found `{seed}`")
                })?);
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    /// The fuzz run, if `--fuzz` was given; `--fuzz-time` and `--fuzz-seed`
    /// without it, or `--filter` with it, are errors.
    pub(crate) fn finish(self, filter: &str) -> Result<Option<FuzzRun>, String> {
        let Some(text) = self.text else {
            if self.time.is_some() || self.seed.is_some() {
                return Err(
                    "`--fuzz-time` and `--fuzz-seed` go with `--fuzz <text>`, which chooses the test, as in `rsc test --fuzz parse --fuzz-time 30s`"
                        .to_string(),
                );
            }
            return Ok(None);
        };
        if !filter.is_empty() {
            return Err(
                "`--fuzz <text>` chooses the test to fuzz; leave out `--filter`".to_string(),
            );
        }
        Ok(Some(FuzzRun {
            text,
            time: self.time.unwrap_or(DEFAULT_TIME),
            seed: self.seed,
        }))
    }
}

/// `10s`, `500ms`, `2m` or `1h`.
fn parse_time(text: &str) -> Result<Duration, String> {
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let amount: u64 = digits
        .parse()
        .ok()
        .filter(|_| !digits.is_empty())
        .ok_or_else(|| {
            format!(
                "`--fuzz-time` takes a time such as `10s`, `500ms`, `2m` or `1h`, found `{text}`"
            )
        })?;
    match &text[digits.len()..] {
        "ms" => Ok(Duration::from_millis(amount)),
        "s" => Ok(Duration::from_secs(amount)),
        "m" => Ok(Duration::from_secs(amount * 60)),
        "h" => Ok(Duration::from_secs(amount * 3600)),
        _ => Err(format!(
            "`--fuzz-time` takes a time with its unit, such as `10s`, `500ms`, `2m` or `1h`, found `{text}`"
        )),
    }
}

pub(crate) fn cmd_fuzz(target: &Path, run: FuzzRun) -> ExitCode {
    let exec = match load_executable(target) {
        Ok(ok) => ok,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };
    let calling_fuzz = exec.program.tests_calling_fuzz();
    let matching: Vec<&String> = calling_fuzz
        .iter()
        .filter(|name| name.contains(&run.text))
        .collect();
    let name = match matching.as_slice() {
        [name] => (*name).clone(),
        [] => {
            eprintln!(
                "error: no test whose name contains `{}` calls `fuzz`",
                run.text
            );
            if calling_fuzz.is_empty() {
                eprintln!(
                    "help: call `fuzz([\"seed\"], fn(text) {{ ... }})` inside a `test`, then name a part of that test"
                );
            } else {
                eprintln!("help: the tests that call `fuzz`:");
                for name in &calling_fuzz {
                    eprintln!("  {name}");
                }
            }
            return ExitCode::FAILURE;
        }
        several => {
            eprintln!(
                "error: {} tests whose name contains `{}` call `fuzz`; `--fuzz` fuzzes one",
                several.len(),
                run.text
            );
            eprintln!("help: give a part of one of these names:");
            for name in several {
                eprintln!("  {name}");
            }
            return ExitCode::FAILURE;
        }
    };

    let sql_state = match SqlState::in_memory() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let seed = run.seed.unwrap_or_else(seed_from_clock);
    println!(
        "fuzzing `{name}` for {}, seed {seed} (repeat with --fuzz-seed {seed})",
        shown_time(run.time)
    );
    let mut vm = exec.make_vm(sql_state);
    let settings = FuzzSettings {
        until: Instant::now() + run.time,
        seed,
    };
    let outcomes = rsc_vm::on_vm_stack(move || vm.fuzz_test(&name, settings));

    let mut failed = false;
    for outcome in &outcomes {
        let runs = outcome.fuzz.as_ref().map_or(0, |report| report.runs);
        if let Some(reason) = &outcome.skipped {
            println!("  SKIP  {} ({reason})", outcome.name);
        } else if outcome.passed {
            println!("  PASS  {} ({runs} inputs)", outcome.name);
        } else {
            failed = true;
            println!("  FAIL  {}", outcome.name);
            if let Some(err) = &outcome.error {
                let err = exec.source_map.runtime_message(err, outcome.error_span);
                for line in err.lines() {
                    println!("        {line}");
                }
            }
            if let Some(input) = outcome
                .fuzz
                .as_ref()
                .and_then(|report| report.failing_input.as_ref())
            {
                println!("        input: {input}");
            }
            if let Some(location) = outcome
                .error_span
                .and_then(|span| exec.source_map.location(span))
            {
                println!("        at {location}");
            }
            println!("        after {runs} inputs; repeat with --fuzz-seed {seed}");
        }
    }
    println!("\ntest result: {}.", if failed { "FAILED" } else { "ok" });
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn seed_from_clock() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos() as u64)
}

fn shown_time(time: Duration) -> String {
    if time.subsec_millis() == 0 {
        format!("{}s", time.as_secs())
    } else {
        format!("{}ms", time.as_millis())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fuzz_time_is_read_with_its_unit() {
        assert_eq!(
            ["500ms", "10s", "2m"].map(|text| parse_time(text).ok()),
            [
                Some(Duration::from_millis(500)),
                Some(Duration::from_secs(10)),
                Some(Duration::from_secs(120))
            ]
        );
    }

    #[test]
    fn a_fuzz_time_without_a_unit_is_an_error() {
        assert!(parse_time("10").is_err());
    }
}

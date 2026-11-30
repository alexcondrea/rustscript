//! Malformed input must end in diagnostics, never in a parser that runs forever.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use rsc_lexer::tokenize;
use rsc_parser::parse_source;

const EXAMPLES: [&str; 3] = [
    include_str!("../../../examples/degrees/app.rsx"),
    include_str!("../../../examples/degrees.rsx"),
    include_str!("../../../examples/v02_ecosystem/app/src/main.rsx"),
];
const REPLACEMENTS: [&str; 14] = [
    "", "<", ">", "{", "}", "(", ")", "[", "]", "=>", ",", "\"", "${", "x",
];
const STALL_LIMIT: Duration = Duration::from_millis(500);

/// Parses every source and returns how many produced diagnostics. A parse that
/// makes no progress for `STALL_LIMIT` ends the whole test process, because a
/// runaway parser allocates memory until the machine is out of it.
fn parse_all(sources: impl Iterator<Item = String>) -> usize {
    let parsed = Arc::new(AtomicUsize::new(0));
    let finished = Arc::new(AtomicBool::new(false));
    let current_source = Arc::new(Mutex::new(String::new()));

    let watchdog = {
        let (parsed, finished, current_source) =
            (parsed.clone(), finished.clone(), current_source.clone());
        thread::spawn(move || {
            let mut last_seen = usize::MAX;
            while !finished.load(Ordering::SeqCst) {
                let now = parsed.load(Ordering::SeqCst);
                if now == last_seen {
                    eprintln!(
                        "parser did not terminate on this input:\n{}",
                        current_source.lock().unwrap()
                    );
                    std::process::exit(101);
                }
                last_seen = now;
                thread::sleep(STALL_LIMIT);
            }
        })
    };

    let mut with_diagnostics = 0;
    for source in sources {
        *current_source.lock().unwrap() = source.clone();
        let (_, diagnostics) = parse_source(0, &source);
        if !diagnostics.is_empty() {
            with_diagnostics += 1;
        }
        parsed.fetch_add(1, Ordering::SeqCst);
    }

    finished.store(true, Ordering::SeqCst);
    watchdog.join().unwrap();
    with_diagnostics
}

fn single_token_mutations(source: &'static str) -> impl Iterator<Item = String> {
    let (tokens, _) = tokenize(0, source);

    tokens.into_iter().flat_map(move |token| {
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        REPLACEMENTS.iter().filter_map(move |replacement| {
            let mutated = format!(
                "{}{replacement}{}",
                source.get(..start)?,
                source.get(end..)?
            );
            Some(mutated)
        })
    })
}

#[test]
fn mock_arm_with_a_wrong_arrow_is_reported_and_parsing_ends() {
    let source = r#"
test "t" {
    mock Sql {
        query(sql, params) < {
            Ok(1)
        }
    } in {
        assert(true)
    }
}
"#;

    let with_diagnostics = parse_all(std::iter::once(source.to_string()));

    assert_eq!(with_diagnostics, 1);
}

#[test]
fn parsing_ends_for_every_single_token_mutation_of_the_examples() {
    let mutations = EXAMPLES.into_iter().flat_map(single_token_mutations);

    let with_diagnostics = parse_all(mutations);

    assert!(with_diagnostics > 0);
}

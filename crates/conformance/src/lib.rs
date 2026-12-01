//! Helpers for tests that run whole RustScript sources through the toolchain.

use std::{
    panic,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use rsc_diagnostics::{Diagnostic, Span};
use rsc_ir::lower_module;
use rsc_leafs::{SqlState, attach_std_leafs, check_imports, preamble_for_imports};
use rsc_lexer::tokenize;
use rsc_parser::{Module, parse_source};
use rsc_typeck::check_module;
use rsc_vm::{VM_STACK_SIZE, Value, Vm, compile_program};

const STALL_LIMIT: Duration = Duration::from_millis(500);
const RUN_LIMIT: Duration = Duration::from_secs(10);
const TOKEN_REPLACEMENTS: [&str; 14] = [
    "", "<", ">", "{", "}", "(", ")", "[", "]", "=>", ",", "\"", "${", "x",
];
const CHARACTER_INSERTIONS: [&str; 9] = ["\"", "$", "{", "}", "<", ">", "/", "\\", "\n"];

/// What `rsc check` does for a single file: lex and parse it, and type-check
/// it together with the standard contracts it imports when it parsed cleanly.
pub fn check_source(source: &str) -> Vec<Diagnostic> {
    checked_module(source).err().unwrap_or_default()
}

/// What `rsc run` does for a single file: check it, then run `main()` on a VM
/// with the standard leafs and an in-memory database. `Ok` holds what `rsc run`
/// prints, `Err` the first diagnostic or the runtime error.
///
/// A run that takes longer than `RUN_LIMIT` ends the whole test process, for
/// the same reason as in `check_all`.
pub fn run_source(source: &str) -> Result<String, String> {
    let (full_module, env) = match checked_module(source) {
        Ok(checked) => checked,
        Err(diagnostics) => return Err(diagnostics[0].message.clone()),
    };
    let program = compile_program(&lower_module(&full_module, &env));

    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .stack_size(VM_STACK_SIZE)
        .spawn(move || {
            let mut vm = Vm::new(program);
            let outcome = SqlState::in_memory().and_then(|sql_state| {
                attach_std_leafs(&mut vm, sql_state);
                vm.run_main()
            });
            let _ = sender.send(outcome);
        })
        .expect("failed to spawn a VM thread");

    let outcome = match receiver.recv_timeout(RUN_LIMIT) {
        Ok(outcome) => outcome,
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            return Err("the toolchain panicked while running the program".to_string());
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            eprintln!("the program did not finish within {RUN_LIMIT:?}:\n{source}");
            std::process::exit(101);
        }
    };
    match outcome? {
        Value::Result { is_ok: false, val } => {
            Err(format!("main() returned Err({})", val.debug_str()))
        }
        Value::Unit => Ok(String::new()),
        value => Ok(value.to_string()),
    }
}

fn checked_module(source: &str) -> Result<(Module, rsc_typeck::TypeEnv), Vec<Diagnostic>> {
    let (user_module, mut diagnostics) = parse_source(0, source);

    let standard_contracts = preamble_for_imports(&user_module);
    let (standard_module, standard_diagnostics) = parse_source(1, &standard_contracts);
    diagnostics.extend(standard_diagnostics);

    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let mut diagnostics = check_imports(&user_module, &[]);
    let full_module = Module {
        items: standard_module
            .items
            .into_iter()
            .chain(user_module.items)
            .collect(),
        span: Span::new(0, 0, 0),
    };
    let (env, type_diagnostics) = check_module(&full_module);
    diagnostics.extend(type_diagnostics);
    if diagnostics.is_empty() {
        Ok((full_module, env))
    } else {
        Err(diagnostics)
    }
}

/// Checks every source and returns how many were rejected with diagnostics.
///
/// A check that makes no progress for `STALL_LIMIT` ends the whole test
/// process, because a runaway toolchain allocates memory until the machine is
/// out of it. A check that panics fails with the input that caused it.
pub fn check_all(sources: impl Iterator<Item = String>) -> usize {
    let checked = Arc::new(AtomicUsize::new(0));
    let finished = Arc::new(AtomicBool::new(false));
    let current_source = Arc::new(Mutex::new(String::new()));

    let watchdog = {
        let (checked, finished, current_source) =
            (checked.clone(), finished.clone(), current_source.clone());
        thread::spawn(move || {
            let mut last_seen = usize::MAX;
            while !finished.load(Ordering::SeqCst) {
                let now = checked.load(Ordering::SeqCst);
                if now == last_seen {
                    eprintln!(
                        "the toolchain did not terminate on this input:\n{}",
                        current_source.lock().unwrap()
                    );
                    std::process::exit(101);
                }
                last_seen = now;
                thread::sleep(STALL_LIMIT);
            }
        })
    };

    let mut rejected = 0;
    for source in sources {
        *current_source.lock().unwrap() = source.clone();
        match panic::catch_unwind(|| check_source(&source)) {
            Ok(diagnostics) if diagnostics.is_empty() => {}
            Ok(_) => rejected += 1,
            Err(_) => {
                finished.store(true, Ordering::SeqCst);
                panic!("the toolchain panicked on this input:\n{source}");
            }
        }
        checked.fetch_add(1, Ordering::SeqCst);
    }

    finished.store(true, Ordering::SeqCst);
    watchdog.join().unwrap();
    rejected
}

/// The source with each token in turn removed or replaced by another token.
pub fn single_token_mutations(source: &'static str) -> impl Iterator<Item = String> {
    let (tokens, _) = tokenize(0, source);

    tokens.into_iter().flat_map(move |token| {
        let (start, end) = (token.span.start as usize, token.span.end as usize);
        TOKEN_REPLACEMENTS.iter().filter_map(move |replacement| {
            Some(format!(
                "{}{replacement}{}",
                source.get(..start)?,
                source.get(end..)?
            ))
        })
    })
}

/// The source with each character in turn removed, and with a character that
/// matters to the lexer inserted before it.
pub fn single_character_mutations(source: &'static str) -> impl Iterator<Item = String> {
    source
        .char_indices()
        .flat_map(move |(position, character)| {
            let after = position + character.len_utf8();
            let removed = format!("{}{}", &source[..position], &source[after..]);
            let inserted = CHARACTER_INSERTIONS.iter().map(move |insertion| {
                format!("{}{insertion}{}", &source[..position], &source[position..])
            });

            std::iter::once(removed).chain(inserted)
        })
}

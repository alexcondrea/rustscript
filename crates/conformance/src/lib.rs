//! Helpers for tests that run whole RustScript sources through the toolchain.

use std::{
    fs, panic,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use rsc_diagnostics::{Diagnostic, SourceMap, Span};
use rsc_ir::lower_module;
use rsc_leafs::{SqlState, attach_std_leafs};
use rsc_lexer::tokenize;
use rsc_parser::Module;
use rsc_pkg::{check_loose_source, check_loose_structured, check_project_structured, load_project};
use rsc_vm::{VM_STACK_SIZE, Value, Vm, compile_program};

// Long enough that a busy CI machine does not look like a check that never ends.
const STALL_LIMIT: Duration = Duration::from_secs(5);
const RUN_LIMIT: Duration = Duration::from_secs(10);
const TOKEN_REPLACEMENTS: [&str; 14] = [
    "", "<", ">", "{", "}", "(", ")", "[", "]", "=>", ",", "\"", "${", "x",
];
const CHARACTER_INSERTIONS: [&str; 9] = ["\"", "$", "{", "}", "<", ">", "/", "\\", "\n"];

/// What `rsc check` does for a single file: lex and parse it, and type-check
/// it together with the standard contracts it imports when it parsed cleanly.
/// The errors it reports, none for a program that checks: a program with only
/// warnings checks (see [`warnings_of_source`]).
pub fn check_source(source: &str) -> Vec<Diagnostic> {
    errors_of(checked_all(source).diagnostics)
}

/// The warnings `rsc check` prints for a single file, whether it checks or not.
pub fn warnings_of_source(source: &str) -> Vec<Diagnostic> {
    warnings_of(checked_all(source).diagnostics)
}

/// What `rsc check` prints for a single file, errors and warnings, as text.
pub fn rendered_source(source: &str) -> String {
    let checked = checked_all(source);
    checked
        .diagnostics
        .iter()
        .map(|diagnostic| match &checked.source_map {
            Some(source_map) => source_map.render(diagnostic),
            None => format!("{}\n", diagnostic.message),
        })
        .collect()
}

fn errors_of(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(Diagnostic::is_error)
        .collect()
}

fn warnings_of(diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics
        .into_iter()
        .filter(|diagnostic| !diagnostic.is_error())
        .collect()
}

/// What `rsc run` does for a single file: check it, then run `main()` on a VM
/// with the standard leafs and an in-memory database. `Ok` holds what `rsc run`
/// prints, line by line, `Err` the first diagnostic or the runtime error.
///
/// A run that takes longer than `RUN_LIMIT` ends the whole test process, for
/// the same reason as in `check_all`.
pub fn run_source(source: &str) -> Result<String, String> {
    let checked = checked_all(source);
    let Some((full_module, env)) = checked.program else {
        return Err(errors_of(checked.diagnostics)[0].message.clone());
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
            let _ = sender.send(outcome.map(|value| (value, vm.stdout.join("\n"))));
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
        (Value::Result { is_ok: false, val }, _) => {
            Err(format!("main() returned Err({})", val.debug_str()))
        }
        (_, printed) => Ok(printed),
    }
}

/// What `rsc dev` does for requests that reach one database: every group of
/// `calls` runs at the same time, each call on a VM of its own, and the next
/// group starts when the one before has ended. A call gives what it returned,
/// shown as `rsc run` shows the value of `main()`, or its runtime error.
pub fn call_on_one_database(source: &str, calls: &[&[&str]]) -> Vec<Result<String, String>> {
    let checked = checked_all(source);
    let Some((full_module, env)) = checked.program else {
        let error = errors_of(checked.diagnostics)[0].message.clone();
        return vec![Err(error)];
    };
    let program = Arc::new(compile_program(&lower_module(&full_module, &env)));
    let calls: Vec<Vec<String>> = calls
        .iter()
        .map(|group| group.iter().map(|name| name.to_string()).collect())
        .collect();
    let outcome = on_vm_thread(move || {
        let sql_state = SqlState::in_memory()?;
        let mut answers = Vec::new();
        for group in calls {
            let handles: Vec<_> = group
                .into_iter()
                .map(|name| {
                    let program = Arc::clone(&program);
                    let sql_state = sql_state.clone();
                    thread::Builder::new()
                        .stack_size(VM_STACK_SIZE)
                        .spawn(move || {
                            let mut vm = Vm::from_arc(program);
                            attach_std_leafs(&mut vm, sql_state);
                            match vm.call_named(&name, &[])? {
                                Value::Result { is_ok: false, val } => {
                                    Ok(format!("Err({})", val.debug_str()))
                                }
                                Value::Unit => Ok(String::new()),
                                value => Ok(value.to_string()),
                            }
                        })
                        .expect("failed to spawn a VM thread")
                })
                .collect();
            for handle in handles {
                answers.push(
                    handle
                        .join()
                        .unwrap_or_else(|_| Err("the call panicked".to_string())),
                );
            }
        }
        Ok(answers)
    });
    outcome.unwrap_or_else(|error| vec![Err(error)])
}

/// What `rsc test` does for a single file: check it, then run every `test`.
/// `Ok` holds what the tests print, `Err` the first diagnostic or the error of
/// the first test that fails.
pub fn run_test_source(source: &str) -> Result<String, String> {
    let checked = checked_all(source);
    let Some((full_module, env)) = checked.program else {
        return Err(errors_of(checked.diagnostics)[0].message.clone());
    };
    let program = compile_program(&lower_module(&full_module, &env));

    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .stack_size(VM_STACK_SIZE)
        .spawn(move || {
            let mut vm = Vm::new(program);
            let outcome = SqlState::in_memory().map(|sql_state| {
                attach_std_leafs(&mut vm, sql_state);
                vm.run_tests()
            });
            let _ = sender.send(outcome.map(|outcomes| (outcomes, vm.stdout.join("\n"))));
        })
        .expect("failed to spawn a VM thread");

    match receiver.recv_timeout(RUN_LIMIT) {
        Ok(Ok((outcomes, printed))) => match outcomes.into_iter().find_map(|outcome| outcome.error)
        {
            Some(error) => Err(error),
            None => Ok(printed),
        },
        Ok(Err(error)) => Err(error),
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err("the toolchain panicked while running the tests".to_string())
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            eprintln!("the tests did not finish within {RUN_LIMIT:?}:\n{source}");
            std::process::exit(101);
        }
    }
}

/// A project in a temporary directory, removed again when the value is
/// dropped. What `rsc check <dir>` and `rsc run <dir>` do for it.
pub struct ProjectFixture {
    root: PathBuf,
}

impl ProjectFixture {
    /// Writes `files` (path relative to the fixture, content) to a new
    /// directory. A file may sit in a package next to the app
    /// (`labels/src/labels.rsx`); the app itself is the directory `app`.
    /// An `app/rsc.toml` without dependencies is added unless one is given.
    pub fn new(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::temp_dir().join(format!(
            "rsc_conformance_{}_{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = fs::remove_dir_all(&root);
        for (path, content) in files {
            write_fixture_file(&root.join(path), content);
        }
        if !files.iter().any(|(path, _)| *path == "app/rsc.toml") {
            write_fixture_file(
                &root.join("app/rsc.toml"),
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n",
            );
        }
        Self { root }
    }

    /// Copies the project directory `source` (with `app/` and any packages
    /// next to it) into a temporary directory.
    pub fn copy_of(source: &Path) -> Self {
        let fixture = Self::new(&[]);
        let _ = fs::remove_dir_all(&fixture.root);
        copy_directory(source, &fixture.root);
        fixture
    }

    /// Replaces or adds a file of the fixture.
    pub fn write(&self, path: &str, content: &str) {
        write_fixture_file(&self.root.join(path), content);
    }

    /// The directory of the app, the one that `rsc` is pointed at.
    pub fn app_dir(&self) -> PathBuf {
        self.root.join("app")
    }

    /// Every diagnostic of the check, errors and warnings, and the source map
    /// that shows them.
    fn checked(&self) -> (Option<SourceMap>, Vec<Diagnostic>) {
        match check_project_structured(&self.app_dir()) {
            Ok(checked) => (Some(checked.source_map), checked.warnings),
            Err(Ok((source_map, diagnostics))) => (Some(source_map), diagnostics),
            Err(Err(message)) => (
                None,
                vec![Diagnostic::error("project", message, Span::new(0, 0, 0))],
            ),
        }
    }

    /// The errors of `rsc check`, none for a project that checks, with or
    /// without warnings.
    pub fn check(&self) -> Vec<Diagnostic> {
        errors_of(self.checked().1)
    }

    /// The warnings of `rsc check`, whether the project checks or not.
    pub fn warnings(&self) -> Vec<Diagnostic> {
        warnings_of(self.checked().1)
    }

    fn checked_loose(&self, dir: &str) -> Vec<Diagnostic> {
        match check_loose_structured(&self.root.join(dir)) {
            Ok(checked) => checked.warnings,
            Err(Ok((_, diagnostics))) => diagnostics,
            Err(Err(message)) => vec![Diagnostic::error("project", message, Span::new(0, 0, 0))],
        }
    }

    /// The errors of `rsc check` for the folder `dir` of the fixture checked
    /// as loose files, without an `rsc.toml`.
    pub fn check_loose(&self, dir: &str) -> Vec<Diagnostic> {
        errors_of(self.checked_loose(dir))
    }

    /// The warnings of `rsc check` for the folder `dir` checked as loose files.
    pub fn warnings_loose(&self, dir: &str) -> Vec<Diagnostic> {
        warnings_of(self.checked_loose(dir))
    }

    /// What `rsc check` prints for the project, errors and warnings, with the
    /// temporary directory cut out of the file names.
    pub fn rendered(&self) -> String {
        let (source_map, diagnostics) = self.checked();
        let rendered: String = diagnostics
            .iter()
            .map(|diagnostic| match &source_map {
                Some(source_map) => source_map.render(diagnostic),
                None => format!("{}\n", diagnostic.message),
            })
            .collect();
        let canonical = fs::canonicalize(&self.root).unwrap_or_else(|_| self.root.clone());
        rendered
            .replace(&format!("{}/", canonical.display()), "")
            .replace(&format!("{}/", self.root.display()), "")
    }

    /// What `rsc run` does: `Ok` holds what it prints, line by line, `Err`
    /// the first diagnostic or the runtime error.
    pub fn run(&self) -> Result<String, String> {
        if let Some(error) = errors_of(self.checked().1).first() {
            return Err(error.message.clone());
        }
        let app_dir = self.app_dir();
        let outcome = on_vm_thread(move || {
            let project = load_project(&app_dir)?;
            let mut vm = project.new_vm(SqlState::in_memory()?);
            let value = vm.run_main()?;
            Ok((value, vm.stdout.join("\n")))
        });
        match outcome? {
            (Value::Result { is_ok: false, val }, _) => {
                Err(format!("main() returned Err({})", val.debug_str()))
            }
            (_, printed) => Ok(printed),
        }
    }

    /// The outcome of every test of the project, as `rsc test` lists them:
    /// its name and `None`, or the error it failed with.
    pub fn run_tests(&self) -> Result<Vec<(String, Option<String>)>, String> {
        if let Some(error) = errors_of(self.checked().1).first() {
            return Err(error.message.clone());
        }
        let app_dir = self.app_dir();
        on_vm_thread(move || {
            let project = load_project(&app_dir)?;
            let mut vm = project.new_vm(SqlState::in_memory()?);
            Ok(vm
                .run_tests()
                .into_iter()
                .map(|outcome| (outcome.name, outcome.error))
                .collect())
        })
    }
}

impl Drop for ProjectFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// A project that lies in the repository, such as one that depends on a
/// native leaf of `leaf_projects/`. The library of a leaf is built on the
/// first load, which may take as long as `cargo build` does; what the project
/// then runs is under the same time limit as every other run.
pub struct RepositoryProject {
    dir: PathBuf,
}

impl RepositoryProject {
    /// The project in `crates/conformance/leaf_projects/<name>`.
    pub fn with_leafs(name: &str) -> Self {
        Self {
            dir: Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("leaf_projects")
                .join(name),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Loads the project the way `rsc run` does, building what is not built.
    pub fn load(&self) -> Result<rsc_pkg::LoadedProject, String> {
        load_project(&self.dir)
    }

    fn on_vm<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Vm) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        self.load()?;
        let dir = self.dir.clone();
        on_vm_thread(move || {
            let project = load_project(&dir)?;
            let mut vm = project.new_vm(SqlState::in_memory()?);
            work(&mut vm)
        })
    }

    /// What `rsc run` prints, line by line, or the error.
    pub fn run(&self) -> Result<String, String> {
        let outcome = self.on_vm(|vm| {
            let value = vm.call_named("main", &[])?;
            Ok((value, vm.stdout.join("\n")))
        })?;
        match outcome {
            (Value::Result { is_ok: false, val }, _) => {
                Err(format!("returned Err({})", val.debug_str()))
            }
            (_, printed) => Ok(printed),
        }
    }

    /// What the function `name` of the root module returns, shown the way
    /// `rsc run` shows the value of `main()`, or the runtime error.
    pub fn call(&self, name: &str) -> Result<String, String> {
        let name = name.to_string();
        match self.on_vm(move |vm| vm.call_named(&name, &[]))? {
            Value::Result { is_ok: false, val } => {
                Err(format!("returned Err({})", val.debug_str()))
            }
            Value::Unit => Ok(String::new()),
            value => Ok(value.to_string()),
        }
    }

    /// The outcome of every test of the project: its name and `None`, or the
    /// error it failed with.
    pub fn run_tests(&self) -> Result<Vec<(String, Option<String>)>, String> {
        self.on_vm(|vm| {
            Ok(vm
                .run_tests()
                .into_iter()
                .map(|outcome| (outcome.name, outcome.error))
                .collect())
        })
    }
}

fn write_fixture_file(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("failed to create a fixture directory");
    }
    fs::write(path, content).expect("failed to write a fixture file");
}

fn copy_directory(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("failed to create a fixture directory");
    for entry in fs::read_dir(from).expect("failed to read a fixture directory") {
        let entry = entry.expect("failed to read a fixture entry");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_directory(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("failed to copy a fixture file");
        }
    }
}

/// Runs `work` on a thread with the stack of the VM. A run that takes longer
/// than `RUN_LIMIT` ends the whole test process, as in `run_source`.
fn on_vm_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let (sender, receiver) = mpsc::channel();
    thread::Builder::new()
        .stack_size(VM_STACK_SIZE)
        .spawn(move || {
            let _ = sender.send(work());
        })
        .expect("failed to spawn a VM thread");
    match receiver.recv_timeout(RUN_LIMIT) {
        Ok(outcome) => outcome,
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            Err("the toolchain panicked while running the project".to_string())
        }
        Err(mpsc::RecvTimeoutError::Timeout) => {
            eprintln!("the project did not finish within {RUN_LIMIT:?}");
            std::process::exit(101);
        }
    }
}

struct CheckedSource {
    source_map: Option<SourceMap>,
    diagnostics: Vec<Diagnostic>,
    /// What there is to run: `None` when the source has an error.
    program: Option<(Module, rsc_typeck::TypeEnv)>,
}

fn checked_all(source: &str) -> CheckedSource {
    match check_loose_source(source) {
        Ok(checked) => CheckedSource {
            source_map: Some(checked.source_map),
            diagnostics: checked.warnings,
            program: Some((checked.full_module, checked.env)),
        },
        Err(Ok((source_map, diagnostics))) => CheckedSource {
            source_map: Some(source_map),
            diagnostics,
            program: None,
        },
        Err(Err(message)) => CheckedSource {
            source_map: None,
            diagnostics: vec![Diagnostic::error("project", message, Span::new(0, 0, 0))],
            program: None,
        },
    }
}

/// Checks every source and returns how many were rejected with diagnostics.
///
/// A check that makes no progress for `STALL_LIMIT` ends the whole test
/// process, because a runaway toolchain allocates memory until the machine is
/// out of it. A check that panics fails with the input that caused it.
pub fn check_all(sources: impl Iterator<Item = String>) -> usize {
    check_all_by(sources, check_source)
}

/// `check_all` with another way to check a source, for example as a file of
/// a project.
pub fn check_all_by(
    sources: impl Iterator<Item = String>,
    check: impl Fn(&str) -> Vec<Diagnostic> + panic::RefUnwindSafe,
) -> usize {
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
        match panic::catch_unwind(|| check(&source)) {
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

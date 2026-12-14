//! `rsc` — Single-binary CLI for RustScript v0.3
//! (`init`, `add`, `build`, `run`, `test`, `check`, `fix`, `fmt`, `symbols`, `dev`, `doc`, `types`).

mod bundle;
mod fuzz;
mod symbols;

use std::env;
use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use rsc_diagnostics::{Diagnostic, SourceMap, Span};
use rsc_fmt::format_source;
use rsc_ir::{lower_module, lower_module_covering};
use rsc_leafs::{SqlState, attach_std_leafs, emit_typescript_dts, leaf_contract, list_std_leafs};
use rsc_parser::Module;
use rsc_pkg::{
    LoadedLeaf, add_dependency, check_loose_structured, check_project_structured,
    find_project_root, init_project, load_project,
};
use rsc_typeck::TypeEnv;
use rsc_vm::{CompiledProgram, Value, Vm, compile_program};

fn main() -> ExitCode {
    if let Some(code) = bundle::maybe_run_standalone() {
        return code;
    }

    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return ExitCode::SUCCESS;
    };

    // Only directly after the command: later arguments of `rsc run` belong to the program.
    if matches!(args.get(1).map(|s| s.as_str()), Some("-h" | "--help")) {
        print_usage();
        return ExitCode::SUCCESS;
    }

    match cmd {
        "init" => cmd_init(&args[1..]),
        "add" => cmd_add(&args[1..]),
        "build" => cmd_build_cli(&args[1..]),
        "check" => cmd_check(&args[1..]),
        "fix" => cmd_fix(&args[1..]),
        "fmt" => cmd_fmt(&args[1..]),
        "symbols" => cmd_symbols(&args[1..]),
        "run" => {
            let target = args.get(1).map(|s| s.as_str()).unwrap_or(".");
            rsc_leafs::env::set_program_args(args.iter().skip(2).cloned().collect());
            cmd_run(Path::new(target))
        }
        "test" => match test_args(&args[1..]) {
            Ok(TestArgs {
                target,
                fuzz: Some(run),
                ..
            }) => fuzz::cmd_fuzz(Path::new(target), run),
            Ok(test) => cmd_test(Path::new(test.target), test.filter, test.cover),
            Err(message) => {
                eprintln!("error: {message}");
                ExitCode::FAILURE
            }
        },
        "dev" => cmd_dev(&args[1..]),
        DEV_PROGRAM => cmd_dev_program(&args[1..]),
        "doc" => cmd_doc(args.get(1).map(|s| s.as_str())),
        "types" => cmd_types(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            ExitCode::SUCCESS
        }
        "-V" | "--version" | "version" => {
            println!("rsc {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("error: unknown command `{other}`\n");
            print_usage();
            ExitCode::FAILURE
        }
    }
}

fn print_usage() {
    println!(
        "RustScript Toolchain (rsc {})\n\n\
         USAGE:\n  \
           rsc init [dir]                          Initialize a new `rsc.toml` project\n  \
           rsc add <spec> [--path <dir>]           Add a pure `.rsx` or native Rust Leaf package\n  \
           rsc build [file.rsx|dir] [-o out_bin]   Bundle app + Leafs into a standalone native binary\n  \
           rsc run [file.rsx|dir]                  Parse, typecheck, and execute `main()` in memory\n  \
           rsc test [file.rsx|dir] [--filter <t>] [--cover]\n                                           Run inline `test \"...\"` blocks with deterministic mocks\n  \
           rsc test [path] --fuzz <t> [--fuzz-time 10s] [--fuzz-seed N]  Fuzz the test calling `fuzz` named <t>\n  \
           rsc check [--json] [file.rsx|dir]       Typecheck `.rsx` sources & packages without executing\n  \
           rsc fix [file.rsx|dir]                  Automatically apply compiler fixes (e.g. missing `!Capabilities`)\n  \
           rsc fmt [--check|--stdin] [file|dir]    Format `.rsx` sources in canonical zero-config style\n  \
           rsc symbols [--json] [file.rsx|dir]     Index project symbols & signatures for IDE hover/go-to-def\n  \
           rsc dev [file.rsx|dir] [options]        Run `main` again on every change + emit `.rsc/types.d.ts`\n  \
           rsc doc [std/sql|std/http|...]          Print compact LLM-ready signatures for a Capability Leaf\n  \
           rsc types [file.rsx|dir] [-o out.d.ts]  Emit TypeScript definitions for `pub struct` / `pub enum`\n\n\
         BUILD / DEV OPTIONS:\n  \
           -o, --out <PATH>    Output executable / `.d.ts` path\n  \
           --static <DIR>      Folder of files shipped with the program (e.g. web/dist): read by `Fs.read_static`, `Http.static_file`\n  \
           --db <PATH>         SQLite database of `rsc dev`, or `:memory:` (default: RSC_DATABASE_URL or ./app.db)\n  \
           --dts <PATH>        Output path for synced TypeScript definitions (default: ./.rsc/types.d.ts)",
        env!("CARGO_PKG_VERSION")
    );
}

fn cmd_build_cli(args: &[String]) -> ExitCode {
    let mut target = PathBuf::from(".");
    let mut out_opt: Option<PathBuf> = None;
    let mut static_dir: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--out" => {
                if let Some(p) = args.get(i + 1) {
                    out_opt = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
            }
            "--static" => {
                if let Some(d) = args.get(i + 1) {
                    static_dir = Some(PathBuf::from(d));
                    i += 2;
                    continue;
                }
            }
            other if !other.starts_with('-') => {
                target = PathBuf::from(other);
            }
            _ => {}
        }
        i += 1;
    }

    bundle::cmd_build(&target, out_opt.as_deref(), static_dir.as_deref(), |p| {
        let exec = load_executable(p)?;
        match exec.program.entry_fn {
            Some(_) => Ok(()),
            None => Err(format!("{}\n", no_main_error(p, &exec.program))),
        }
    })
}

fn cmd_fmt(args: &[String]) -> ExitCode {
    let mut check_only = false;
    let mut stdin_mode = false;
    let mut target_str = ".";
    for a in args {
        match a.as_str() {
            "--check" => check_only = true,
            "--stdin" => stdin_mode = true,
            other if !other.starts_with('-') => target_str = other,
            other => {
                eprintln!(
                    "error: `rsc fmt` has no flag `{other}`; it takes `--check` or `--stdin` and a file or folder"
                );
                return ExitCode::FAILURE;
            }
        }
    }

    if stdin_mode {
        let mut src = String::new();
        if let Err(e) = std::io::stdin().read_to_string(&mut src) {
            eprintln!("error: failed reading stdin: {e}");
            return ExitCode::FAILURE;
        }
        return match format_source(&src) {
            Ok(formatted) => {
                print!("{formatted}");
                ExitCode::SUCCESS
            }
            Err(diags) => {
                let mut sm = SourceMap::new();
                sm.add_file("<stdin>", &src);
                for d in &diags {
                    eprint!("{}", sm.render(d));
                }
                ExitCode::FAILURE
            }
        };
    }

    let target = Path::new(target_str);
    let mut files = Vec::new();
    if let Err(e) = collect_rsx_files(target, &mut files) {
        eprintln!("error: {e}");
        return ExitCode::FAILURE;
    }
    if files.is_empty() {
        eprintln!("error: no `.rsx` files found in `{}`", target.display());
        return ExitCode::FAILURE;
    }

    let mut changed = 0usize;
    for f in &files {
        let src = match fs::read_to_string(f) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: failed reading `{}`: {e}", f.display());
                return ExitCode::FAILURE;
            }
        };
        let formatted = match format_source(&src) {
            Ok(out) => out,
            Err(diags) => {
                let mut sm = SourceMap::new();
                sm.add_file(f.to_string_lossy().to_string(), &src);
                for d in &diags {
                    eprint!("{}", sm.render(d));
                }
                return ExitCode::FAILURE;
            }
        };
        if formatted != src {
            changed += 1;
            if check_only {
                eprintln!("would reformat `{}`", f.display());
            } else if let Err(e) = fs::write(f, formatted) {
                eprintln!("error: failed writing `{}`: {e}", f.display());
                return ExitCode::FAILURE;
            }
        }
    }

    if check_only && changed > 0 {
        eprintln!("error: {changed} file(s) need formatting (run `rsc fmt`)");
        return ExitCode::FAILURE;
    }

    println!(
        "ok: formatted {} file(s) ({changed} updated) in `{}`",
        files.len(),
        target.display()
    );
    ExitCode::SUCCESS
}

fn cmd_symbols(args: &[String]) -> ExitCode {
    let mut target_str = ".";
    for a in args {
        if a != "--json" && !a.starts_with('-') {
            target_str = a.as_str();
        }
    }
    println!("{}", symbols::extract_symbols_json(Path::new(target_str)));
    ExitCode::SUCCESS
}

fn cmd_init(args: &[String]) -> ExitCode {
    let target_arg = args.first().map(|s| s.as_str()).unwrap_or(".");
    let dir = PathBuf::from(target_arg);
    let abs = if dir.is_absolute() {
        dir.clone()
    } else {
        env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("."))
            .join(&dir)
    };
    let name = abs
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty() && *s != ".")
        .unwrap_or("app")
        .replace('-', "_");

    match init_project(&dir, &name) {
        Ok(()) => {
            println!(
                "ok: initialized RustScript package `{name}` in `{}`",
                dir.display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_add(args: &[String]) -> ExitCode {
    let mut spec: Option<String> = None;
    let mut path_opt: Option<PathBuf> = None;
    let mut project_dir: Option<PathBuf> = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--path" => {
                if let Some(p) = args.get(i + 1) {
                    path_opt = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
            }
            "--project" | "-C" => {
                if let Some(p) = args.get(i + 1) {
                    project_dir = Some(PathBuf::from(p));
                    i += 2;
                    continue;
                }
            }
            other if !other.starts_with('-') => {
                spec = Some(other.to_string());
            }
            _ => {}
        }
        i += 1;
    }

    let resolved_spec = match (&spec, &path_opt) {
        (Some(s), _) => s.clone(),
        (None, Some(p)) => p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("dep")
            .to_string(),
        (None, None) => {
            eprintln!("error: `rsc add` requires `<org/repo[#subpath][@tag]>` or `--path <dir>`");
            return ExitCode::FAILURE;
        }
    };

    let base_dir = project_dir.unwrap_or_else(|| PathBuf::from("."));
    let root = find_project_root(&base_dir).unwrap_or(base_dir);

    match add_dependency(&root, &resolved_spec, path_opt.as_deref()) {
        Ok(dep_name) => {
            println!(
                "ok: added dependency `{dep_name}` to `{}`",
                root.join("rsc.toml").display()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn collect_rsx_files(path: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_file() {
        out.push(path.to_path_buf());
        return Ok(());
    }
    if !path.exists() {
        return Err(format!("path `{}` does not exist", path.display()));
    }
    let mut entries: Vec<_> = fs::read_dir(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.path());

    for entry in entries {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || matches!(name, "target" | "node_modules" | "prebuilt") {
            continue;
        }
        if p.is_dir() {
            collect_rsx_files(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("rsx") {
            out.push(p);
        }
    }
    Ok(())
}

struct CheckedBundle {
    user_module: Module,
    full_module: Module,
    env: TypeEnv,
    latest_mtime: Option<SystemTime>,
    warnings: Vec<Diagnostic>,
    source_map: SourceMap,
}

fn render_all(sm: &SourceMap, diagnostics: &[Diagnostic]) -> String {
    let mut rendered = String::new();
    for d in diagnostics {
        rendered.push_str(&sm.render(d));
        rendered.push('\n');
    }
    rendered
}

struct CheckFailure {
    sm: SourceMap,
    diagnostics: Vec<Diagnostic>,
}

fn latest_mtime_of(files: &[PathBuf]) -> Option<SystemTime> {
    files
        .iter()
        .filter_map(|f| fs::metadata(f).ok()?.modified().ok())
        .max()
}

/// Loads `.rsx` file(s) or an `rsc.toml` project, injects deduplicated Leaf contracts while
/// keeping exact per-file diagnostic spans, and runs bidirectional typechecking.
fn load_and_check_structured(target: &Path) -> Result<CheckedBundle, Result<CheckFailure, String>> {
    if let Some(proj_root) = find_project_root(target) {
        return match check_project_structured(&proj_root) {
            Ok(checked) => {
                let latest_mtime = latest_mtime_of(&checked.loaded_files);
                Ok(CheckedBundle {
                    user_module: checked.user_module,
                    full_module: checked.full_module,
                    env: checked.env,
                    latest_mtime,
                    warnings: checked.warnings,
                    source_map: checked.source_map,
                })
            }
            Err(Ok((sm, diagnostics))) => Err(Ok(CheckFailure { sm, diagnostics })),
            Err(Err(msg)) => Err(Err(msg)),
        };
    }

    match check_loose_structured(target) {
        Ok(checked) => Ok(CheckedBundle {
            user_module: checked.user_module,
            full_module: checked.full_module,
            env: checked.env,
            latest_mtime: latest_mtime_of(&checked.loaded_files),
            warnings: checked.warnings,
            source_map: checked.source_map,
        }),
        Err(Ok((sm, diagnostics))) => Err(Ok(CheckFailure { sm, diagnostics })),
        Err(Err(msg)) => Err(Err(msg)),
    }
}

/// Set for the program `rsc dev` runs: `rsc dev` has printed its warnings.
static WARNINGS_PRINTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Prints `warnings` to stderr, unless `rsc dev` has printed them.
fn print_warnings(source_map: &SourceMap, warnings: &[Diagnostic]) {
    if !WARNINGS_PRINTED.load(std::sync::atomic::Ordering::Relaxed) {
        eprint!("{}", render_all(source_map, warnings));
    }
}

/// Checks `target`; the warnings are printed to stderr and do not fail it.
fn load_and_check(target: &Path) -> Result<CheckedBundle, String> {
    match load_and_check_structured(target) {
        Ok(b) => {
            print_warnings(&b.source_map, &b.warnings);
            Ok(b)
        }
        Err(Ok(fail)) => Err(render_all(&fail.sm, &fail.diagnostics)),
        Err(Err(msg)) => Err(msg),
    }
}

struct ExecutableBundle {
    user_module: Module,
    full_module: Module,
    env: TypeEnv,
    program: Arc<CompiledProgram>,
    leafs: Vec<LoadedLeaf>,
    watched_files: Vec<PathBuf>,
    latest_mtime: Option<SystemTime>,
    source_map: SourceMap,
}

impl ExecutableBundle {
    fn make_vm(&self, sql_state: SqlState) -> Vm {
        let mut vm = Vm::from_arc(self.program.clone());
        attach_std_leafs(&mut vm, sql_state);
        for leaf in &self.leafs {
            leaf.attach(&mut vm);
        }
        vm
    }
}

fn load_executable(target: &Path) -> Result<ExecutableBundle, String> {
    if let Some(proj_root) = find_project_root(target) {
        let proj = load_project(&proj_root)?;
        print_warnings(&proj.source_map, &proj.warnings);
        let latest_mtime = latest_mtime_of(&proj.loaded_files);
        return Ok(ExecutableBundle {
            user_module: proj.user_module,
            full_module: proj.full_module,
            env: proj.env,
            program: proj.program,
            leafs: proj.leafs,
            watched_files: proj.loaded_files,
            latest_mtime,
            source_map: proj.source_map,
        });
    }

    let mut files = Vec::new();
    let _ = collect_rsx_files(target, &mut files);
    let bundle = load_and_check(target)?;
    let ir = lower_module(&bundle.full_module, &bundle.env);
    let program = Arc::new(compile_program(&ir));
    Ok(ExecutableBundle {
        user_module: bundle.user_module,
        full_module: bundle.full_module,
        env: bundle.env,
        program,
        leafs: Vec::new(),
        watched_files: files,
        latest_mtime: bundle.latest_mtime,
        source_map: bundle.source_map,
    })
}

fn open_sql_from_env_or(default_db: &str) -> Result<SqlState, String> {
    let db = env::var("RSC_DATABASE_URL").unwrap_or_else(|_| default_db.to_string());
    if db == ":memory:" {
        SqlState::in_memory()
    } else {
        SqlState::open_file(&db)
    }
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn opt_json_str(opt: &Option<String>) -> String {
    match opt {
        Some(s) => json_escape(s),
        None => "null".to_string(),
    }
}

fn cmd_check(args: &[String]) -> ExitCode {
    let mut json_mode = false;
    let mut target_str = ".";
    for a in args {
        if a == "--json" {
            json_mode = true;
        } else {
            target_str = a.as_str();
        }
    }
    let target = Path::new(target_str);
    let t0 = Instant::now();

    if !json_mode {
        return match load_and_check(target) {
            Ok(bundle) => {
                let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
                println!(
                    "ok: checked {} item(s) in `{}` ({elapsed_ms:.2}ms)",
                    bundle.user_module.items.len(),
                    target.display()
                );
                ExitCode::SUCCESS
            }
            Err(msg) => {
                eprint!("{msg}");
                ExitCode::FAILURE
            }
        };
    }

    let canon_target_file = if target.is_file() {
        fs::canonicalize(target).ok()
    } else {
        None
    };

    let shown = match load_and_check_structured(target) {
        Ok(bundle) => Ok((bundle.source_map, bundle.warnings)),
        Err(Ok(fail)) => Ok((fail.sm, fail.diagnostics)),
        Err(Err(err_msg)) => Err(err_msg),
    };
    match shown {
        Ok((sm, diagnostics)) => {
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let shown_diagnostics: Vec<&Diagnostic> = diagnostics
                .iter()
                .filter(|d| {
                    let Some(ref target_canon) = canon_target_file else {
                        return true;
                    };
                    let Some(f) = sm.get(d.span.file_id) else {
                        return true;
                    };
                    fs::canonicalize(&f.name)
                        .map(|c| &c == target_canon)
                        .unwrap_or(true)
                })
                .collect();
            let ok_filtered = !shown_diagnostics.iter().any(|d| d.is_error());
            let items: Vec<String> = shown_diagnostics
                .iter()
                .map(|d| {
                    let sev = match d.severity {
                        rsc_diagnostics::Severity::Error => "error",
                        rsc_diagnostics::Severity::Warning => "warning",
                    };
                    let (file_name, sl, sc, el, ec) = if let Some(f) = sm.get(d.span.file_id) {
                        let (sl, sc) = f.line_col(d.span.start);
                        let (el, ec) = f.line_col(d.span.end);
                        (f.name.as_str(), sl, sc, el, ec)
                    } else {
                        (target_str, 1, 1, 1, 2)
                    };
                    let fix_json = if let Some(fx) = &d.fix {
                        if let Some(f) = sm.get(fx.span.file_id) {
                            let (fsl, fsc) = f.line_col(fx.span.start);
                            let (fel, fec) = f.line_col(fx.span.end);
                            format!(
                                "{{\"start_line\":{fsl},\"start_col\":{fsc},\"end_line\":{fel},\"end_col\":{fec},\"replacement\":{}}}",
                                json_escape(&fx.replacement)
                            )
                        } else {
                            "null".to_string()
                        }
                    } else {
                        "null".to_string()
                    };
                    let related_json = d
                        .related
                        .as_ref()
                        .and_then(|related| {
                            let f = sm.get(related.span.file_id)?;
                            let (line, col) = f.line_col(related.span.start);
                            Some(format!(
                                "{{\"label\":{},\"file\":{},\"line\":{line},\"col\":{col}}}",
                                json_escape(&related.label),
                                json_escape(&f.name)
                            ))
                        })
                        .unwrap_or_else(|| "null".to_string());
                    format!(
                        "{{\"severity\":{},\"phase\":{},\"message\":{},\"file\":{},\"start_line\":{sl},\"start_col\":{sc},\"end_line\":{el},\"end_col\":{ec},\"expected\":{},\"found\":{},\"help\":{},\"fix\":{fix_json},\"related\":{related_json}}}",
                        json_escape(sev),
                        json_escape(d.phase),
                        json_escape(&d.message),
                        json_escape(file_name),
                        opt_json_str(&d.expected),
                        opt_json_str(&d.found),
                        opt_json_str(&d.help),
                    )
                })
                .collect();
            println!(
                "{{\"ok\":{ok_filtered},\"elapsed_ms\":{elapsed_ms:.3},\"diagnostics\":[{}]}}",
                items.join(",")
            );
            if ok_filtered {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(err_msg) => {
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!(
                "{{\"ok\":false,\"elapsed_ms\":{elapsed_ms:.3},\"diagnostics\":[{{\"severity\":\"error\",\"phase\":\"io\",\"message\":{},\"file\":{},\"start_line\":1,\"start_col\":1,\"end_line\":1,\"end_col\":2,\"expected\":null,\"found\":null,\"help\":null,\"fix\":null}}]}}",
                json_escape(&err_msg),
                json_escape(target_str),
            );
            ExitCode::FAILURE
        }
    }
}

fn merge_same_span_edits(edits: Vec<rsc_diagnostics::TextEdit>) -> Vec<rsc_diagnostics::TextEdit> {
    let mut by_span: std::collections::BTreeMap<(u32, u32), Vec<String>> =
        std::collections::BTreeMap::new();
    let mut file_id = 0u32;
    for ed in edits {
        file_id = ed.span.file_id;
        let list = by_span.entry((ed.span.start, ed.span.end)).or_default();
        if !list.contains(&ed.replacement) {
            list.push(ed.replacement);
        }
    }

    let mut merged: Vec<rsc_diagnostics::TextEdit> = by_span
        .into_iter()
        .map(|((start, end), parts)| {
            let mut combined = String::new();
            for (idx, part) in parts.into_iter().enumerate() {
                if idx == 0 {
                    combined.push_str(&part);
                } else if let Some(cap) = part.strip_prefix(" !") {
                    combined.push_str(", !");
                    combined.push_str(cap);
                } else {
                    combined.push_str(&part);
                }
            }
            rsc_diagnostics::TextEdit {
                span: Span::new(file_id, start, end),
                replacement: combined,
            }
        })
        .collect();

    merged.sort_by_key(|edit| std::cmp::Reverse(edit.span.start));
    merged
}

fn cmd_fix(args: &[String]) -> ExitCode {
    let target_str = args.first().map(|s| s.as_str()).unwrap_or(".");
    let target = Path::new(target_str);

    let mut total_applied = 0usize;
    let mut touched_files: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();

    for _pass in 0..8 {
        let fail = match load_and_check_structured(target) {
            Ok(bundle) => CheckFailure {
                sm: bundle.source_map,
                diagnostics: bundle.warnings,
            },
            Err(Ok(f)) => f,
            Err(Err(msg)) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        };
        let has_error = fail.diagnostics.iter().any(Diagnostic::is_error);

        let mut edits_by_file: std::collections::BTreeMap<u32, Vec<rsc_diagnostics::TextEdit>> =
            std::collections::BTreeMap::new();
        for d in &fail.diagnostics {
            if let Some(fx) = &d.fix {
                edits_by_file
                    .entry(fx.span.file_id)
                    .or_default()
                    .push(fx.clone());
            }
        }

        if edits_by_file.is_empty() && !has_error {
            if total_applied == 0 {
                println!("ok: no fixes needed in `{}`", target.display());
            } else {
                println!(
                    "ok: applied {total_applied} automatic fix(es) across {} file(s) in `{}`",
                    touched_files.len(),
                    target.display()
                );
            }
            eprint!("{}", render_all(&fail.sm, &fail.diagnostics));
            return ExitCode::SUCCESS;
        }

        if edits_by_file.is_empty() {
            if total_applied > 0 {
                println!(
                    "applied {total_applied} automatic fix(es) across {} file(s), with remaining diagnostics:",
                    touched_files.len()
                );
            } else {
                eprintln!(
                    "error: diagnostics in `{}` cannot be auto-fixed yet:",
                    target.display()
                );
            }
            for d in &fail.diagnostics {
                eprint!("{}", fail.sm.render(d));
            }
            return ExitCode::FAILURE;
        }

        let mut pass_applied = 0usize;
        for (fid, raw_edits) in edits_by_file {
            let Some(sf) = fail.sm.get(fid) else { continue };
            if sf.name == "<std>" {
                continue;
            }
            let raw_count = raw_edits.len();
            let edits = merge_same_span_edits(raw_edits);

            let mut updated = sf.src.clone();
            for ed in &edits {
                let s = (ed.span.start as usize).min(updated.len());
                let e = (ed.span.end as usize).min(updated.len());
                updated.replace_range(s..e, &ed.replacement);
            }

            if let Err(err) = fs::write(&sf.name, updated) {
                eprintln!("error: failed to write `{}`: {err}", sf.name);
                return ExitCode::FAILURE;
            }
            pass_applied += raw_count;
            touched_files.insert(sf.name.clone());
        }

        if pass_applied == 0 {
            break;
        }
        total_applied += pass_applied;
    }

    println!(
        "ok: applied {total_applied} automatic fix(es) across {} file(s) in `{}`",
        touched_files.len(),
        target.display()
    );
    ExitCode::SUCCESS
}

fn cmd_run(target: &Path) -> ExitCode {
    let exec = match load_executable(target) {
        Ok(ok) => ok,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    if exec.program.entry_fn.is_none() {
        eprintln!("{}", no_main_error(target, &exec.program));
        return ExitCode::FAILURE;
    }

    let sql_state = match open_sql_from_env_or(":memory:") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let located = exec.source_map.clone();
    rsc_leafs::server::set_error_locator(Arc::new(move |span| located.location(span)));
    let mut vm = exec.make_vm(sql_state);

    let (result, at) = rsc_vm::on_vm_stack(move || {
        let result = vm.run_main();
        (result, vm.error_span())
    });
    match result {
        Ok(Value::Result { is_ok: false, val }) => {
            eprintln!("runtime error: main() returned Err({})", val.debug_str());
            ExitCode::FAILURE
        }
        Ok(_) => ExitCode::SUCCESS,
        Err(err) if let Some(status) = rsc_diagnostics::exit_status(&err) => ExitCode::from(status),
        Err(err) => {
            let err = exec.source_map.runtime_message(&err, at);
            match at.and_then(|span| exec.source_map.location(span)) {
                Some(location) => eprintln!("runtime error: {err} at {location}"),
                None => eprintln!("runtime error: {err}"),
            }
            ExitCode::FAILURE
        }
    }
}

/// What `rsc test` was asked for.
struct TestArgs<'a> {
    target: &'a str,
    /// The part of a test name that selects the tests to run.
    filter: &'a str,
    /// Whether to report the statements the tests ran.
    cover: bool,
    /// The fuzz run asked for.
    fuzz: Option<fuzz::FuzzRun>,
}

/// `rsc test [file.rsx|dir] [--filter <text>] [--cover] [--fuzz <text> ...]`.
fn test_args(args: &[String]) -> Result<TestArgs<'_>, String> {
    let mut target = None;
    let mut filter = "";
    let mut cover = false;
    let mut fuzz = fuzz::FuzzOptions::default();
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--filter" {
            filter = rest
                .next()
                .ok_or("`--filter` needs a part of a test name, as in `rsc test --filter login`")?;
        } else if arg == "--cover" {
            cover = true;
        } else if fuzz.read(arg, &mut rest)? {
        } else if arg.starts_with("--") {
            return Err(format!(
                "`rsc test` has no option `{arg}`; it takes `--filter <text>`, `--cover` and `--fuzz <text>` with `--fuzz-time` and `--fuzz-seed`"
            ));
        } else if target.replace(arg.as_str()).is_some() {
            return Err("`rsc test` runs one file or folder".to_string());
        }
    }
    let fuzz = fuzz.finish(filter)?;
    if cover && fuzz.is_some() {
        return Err("`--cover` reports a test run; it is not used with `--fuzz`".to_string());
    }
    Ok(TestArgs {
        target: target.unwrap_or("."),
        filter,
        cover,
        fuzz,
    })
}

fn cmd_test(target: &Path, filter: &str, cover: bool) -> ExitCode {
    let t0 = Instant::now();
    let mut exec = match load_executable(target) {
        Ok(ok) => ok,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };
    if cover {
        let own_files = files_of(&exec.user_module);
        let ir = lower_module_covering(&exec.full_module, &exec.env, &own_files);
        exec.program = Arc::new(compile_program(&ir));
    }

    let sql_state = match SqlState::in_memory() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let mut vm = exec.make_vm(sql_state);
    let part = filter.to_string();
    let total = vm.program().tests.len();
    let program = vm.program().clone();
    let outcomes = rsc_vm::on_vm_stack(move || vm.run_tests_named(&part));
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;
    for o in &outcomes {
        if let Some(reason) = &o.skipped {
            skipped += 1;
            println!("  SKIP  {} ({reason})", o.name);
        } else if o.passed {
            passed += 1;
            println!("  PASS  {}", o.name);
        } else {
            failed += 1;
            println!("  FAIL  {}", o.name);
            if let Some(err) = &o.error {
                let err = exec.source_map.runtime_message(err, o.error_span);
                for line in err.lines() {
                    println!("        {line}");
                }
            }
            if let Some(input) = o.fuzz.as_ref().and_then(|f| f.failing_input.as_ref()) {
                println!("        input: {input}");
            }
            if let Some(location) = o.error_span.and_then(|span| exec.source_map.location(span)) {
                println!("        at {location}");
            }
        }
    }

    let filtered_out = total - outcomes.len();
    let filtered = if filtered_out == 0 {
        String::new()
    } else {
        format!("; {filtered_out} filtered out")
    };
    let skipped = if skipped == 0 {
        String::new()
    } else {
        format!("; {skipped} skipped")
    };
    println!(
        "\ntest result: {}. {passed} passed; {failed} failed{skipped}{filtered} ({elapsed_ms:.2}ms)",
        if failed == 0 { "ok" } else { "FAILED" }
    );
    if cover {
        print!(
            "{}",
            coverage_report(&program.coverage(), &exec.source_map, target)
        );
    }

    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// The files whose functions, methods and tests `module` declares.
fn files_of(module: &Module) -> std::collections::HashSet<u32> {
    let mut files = std::collections::HashSet::new();
    for item in &module.items {
        match item {
            rsc_parser::Item::Fn(f) => {
                files.insert(f.span.file_id);
            }
            rsc_parser::Item::Impl(imp) => {
                files.extend(imp.methods.iter().map(|m| m.span.file_id));
            }
            _ => {}
        }
    }
    files
}

/// The coverage of `points` per file, as `rsc test --cover` prints it: one
/// line per file sorted by path with its share of statements that ran and
/// the lines of those that did not, then the total. A file without
/// statements outside `test` blocks is not listed.
fn coverage_report(points: &[(Span, bool)], source_map: &SourceMap, target: &Path) -> String {
    use std::collections::{BTreeMap, BTreeSet};

    #[derive(Default)]
    struct FileCoverage {
        statements: BTreeMap<u32, bool>,
        lines_run: BTreeSet<usize>,
        lines: BTreeSet<usize>,
    }

    let mut files: BTreeMap<String, FileCoverage> = BTreeMap::new();
    for (span, hit) in points {
        let Some(file) = source_map.get(span.file_id) else {
            continue;
        };
        let entry = files.entry(shown_path(&file.name, target)).or_default();
        let ran = entry.statements.entry(span.start).or_insert(false);
        *ran |= *hit;
        let (line, _) = file.line_col(span.start);
        entry.lines.insert(line);
        if *hit {
            entry.lines_run.insert(line);
        }
    }

    if files.is_empty() {
        return "\ncoverage: no statements outside `test` blocks\n".to_string();
    }
    let percent = |run: usize, all: usize| run as f64 * 100.0 / all as f64;
    let width = files
        .keys()
        .map(|name| name.len())
        .max()
        .unwrap_or(0)
        .max(5);
    let mut out = String::from("\ncoverage:\n");
    let (mut total_run, mut total_all) = (0, 0);
    for (name, file) in &files {
        let all = file.statements.len();
        let run = file.statements.values().filter(|ran| **ran).count();
        total_run += run;
        total_all += all;
        let missed = uncovered_ranges(&file.lines, &file.lines_run);
        let missed = if missed.is_empty() {
            String::new()
        } else {
            format!("  uncovered: {missed}")
        };
        out.push_str(&format!(
            "  {name:<width$}  {:>5.1}%  ({run}/{all}){missed}\n",
            percent(run, all)
        ));
    }
    out.push_str(&format!(
        "  {:<width$}  {:>5.1}%  ({total_run}/{total_all})\n",
        "total",
        percent(total_run, total_all)
    ));
    out
}

/// The lines with statements of which none ran, as ranges: `12-14, 20`. A
/// range spans the lines without statements between two such lines.
fn uncovered_ranges(
    lines: &std::collections::BTreeSet<usize>,
    lines_run: &std::collections::BTreeSet<usize>,
) -> String {
    let mut ranges: Vec<(usize, usize)> = Vec::new();
    let mut extend_last = false;
    for &line in lines {
        if lines_run.contains(&line) {
            extend_last = false;
            continue;
        }
        match ranges.last_mut() {
            Some((_, end)) if extend_last => *end = line,
            _ => ranges.push((line, line)),
        }
        extend_last = true;
    }
    ranges
        .iter()
        .map(|&(start, end)| {
            if start == end {
                start.to_string()
            } else {
                format!("{start}-{end}")
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `name` relative to the folder `rsc test` was pointed at, `/`-separated.
fn shown_path(name: &str, target: &Path) -> String {
    let root = find_project_root(target).unwrap_or_else(|| {
        if target.is_file() {
            target.parent().unwrap_or(Path::new(".")).to_path_buf()
        } else {
            target.to_path_buf()
        }
    });
    let path = Path::new(name);
    let shown = path
        .strip_prefix(&root)
        .ok()
        .map(Path::to_path_buf)
        .or_else(|| {
            let canonical_root = fs::canonicalize(&root).ok()?;
            let canonical = fs::canonicalize(path).ok()?;
            Some(canonical.strip_prefix(canonical_root).ok()?.to_path_buf())
        })
        .unwrap_or_else(|| path.to_path_buf());
    shown.to_string_lossy().replace('\\', "/")
}

fn cmd_doc(leaf: Option<&str>) -> ExitCode {
    let Some(name) = leaf else {
        println!("Available RustScript Standard Capability Leafs:\n");
        for item in list_std_leafs() {
            println!("  - {item:<12}  (inspect with `rsc doc {item}`)");
        }
        return ExitCode::SUCCESS;
    };

    let normalized = if name.starts_with("std/") {
        name.to_string()
    } else {
        format!("std/{name}")
    };

    match leaf_contract(&normalized) {
        Some(contract) => {
            println!("// Leaf Contract: {normalized}\n{contract}");
            ExitCode::SUCCESS
        }
        None => {
            eprintln!(
                "error: unknown Leaf `{name}`. Available Leafs: {}",
                list_std_leafs().join(", ")
            );
            ExitCode::FAILURE
        }
    }
}

fn cmd_types(args: &[String]) -> ExitCode {
    let mut target = PathBuf::from(".");
    let mut out_path: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "-o" || args[i] == "--out" {
            if let Some(p) = args.get(i + 1) {
                out_path = Some(PathBuf::from(p));
                i += 2;
                continue;
            }
        } else {
            target = PathBuf::from(&args[i]);
        }
        i += 1;
    }

    let bundle = match load_and_check(&target) {
        Ok(b) => b,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    let dts = emit_typescript_dts(&bundle.user_module, &bundle.env);
    if let Some(path) = out_path {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = fs::create_dir_all(parent);
        }
        if let Err(e) = fs::write(&path, &dts) {
            eprintln!("error: failed to write `{}`: {e}", path.display());
            return ExitCode::FAILURE;
        }
        println!("ok: wrote TypeScript definitions to `{}`", path.display());
    } else {
        print!("{dts}");
    }
    ExitCode::SUCCESS
}

/// The server flags `rsc dev` and built executables took before a server was
/// a call of `main`; each is now a field of `HttpServer`.
const SERVER_FLAGS: [&str; 6] = [
    "--port",
    "--tls-cert",
    "--tls-key",
    "--tls-client-ca",
    "--body-limit",
    "--request-timeout",
];

/// How often `rsc dev` looks whether a watched file changed.
const DEV_POLL: std::time::Duration = std::time::Duration::from_millis(200);

/// `rsc dev`: checks the program, writes its TypeScript definitions and
/// runs `main` in a process of its own; when a watched file changes and the
/// program still checks, it writes them again and runs `main` afresh. A
/// process is the one way to stop everything a `main` started (servers,
/// workers, a loop that never calls a capability) and to start it clean.
fn cmd_dev(args: &[String]) -> ExitCode {
    let mut target = PathBuf::from(".");
    let mut static_dir: Option<PathBuf> = None;
    let mut db_path: Option<String> = None;
    let mut dts_path = PathBuf::from(".rsc/types.d.ts");

    let mut i = 0;
    while i < args.len() {
        let value = args.get(i + 1);
        match args[i].as_str() {
            "--static" | "--db" | "--dts" if value.is_none() => {
                eprintln!("error: `{}` needs a value after it", args[i]);
                return ExitCode::FAILURE;
            }
            "--static" => static_dir = value.map(PathBuf::from),
            "--db" => db_path = value.cloned(),
            "--dts" => dts_path = value.map(PathBuf::from).unwrap_or(dts_path),
            flag if SERVER_FLAGS.contains(&flag) => {
                eprintln!(
                    "error: `rsc dev` has no flag `{flag}`; the program sets up its server in `main`\n  = help: `Http.serve(routes, HttpServer {{ address: \"127.0.0.1:8080\", tls: Some(HttpTls {{ certificate: \"cert.pem\", key: \"key.pem\" }}), body_limit: 10485760, request_timeout_ms: Some(30000) }})`"
                );
                return ExitCode::FAILURE;
            }
            flag if flag.starts_with('-') => {
                eprintln!(
                    "error: `rsc dev` has no flag `{flag}`; it takes `--static <dir>`, `--db <path>` and `--dts <path>`"
                );
                return ExitCode::FAILURE;
            }
            other => {
                target = PathBuf::from(other);
                i += 1;
                continue;
            }
        }
        i += 2;
    }

    let t0 = Instant::now();
    let exec = match load_executable(&target) {
        Ok(ok) => ok,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };
    if exec.program.entry_fn.is_none() {
        eprintln!("{}", no_main_error(&target, &exec.program));
        return ExitCode::FAILURE;
    }
    write_dts(&dts_path, &exec);

    let resolved_db = db_path
        .or_else(|| env::var("RSC_DATABASE_URL").ok())
        .unwrap_or_else(|| "./app.db".to_string());
    let start = || run_dev_program(&target, static_dir.as_deref(), &resolved_db);
    let mut running = match start() {
        Ok(child) => child,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "rsc dev ready in {:.2}ms\n  module: `{}`\n  sqlite: `{resolved_db}`\n  types:  `{}`",
        t0.elapsed().as_secs_f64() * 1000.0,
        target.display(),
        dts_path.display()
    );

    let mut watched = exec.watched_files;
    let mut mtime = exec.latest_mtime;
    let mut ended = false;
    loop {
        std::thread::sleep(DEV_POLL);
        if !ended && let Ok(Some(status)) = running.try_wait() {
            ended = true;
            println!("  `main` ended ({status}); waiting for a change");
        }
        let current = latest_mtime_of(&watched);
        if current == mtime {
            continue;
        }
        mtime = current;
        let exec = match load_executable(&target) {
            Ok(exec) => exec,
            Err(msg) => {
                eprint!("{msg}");
                continue;
            }
        };
        if exec.program.entry_fn.is_none() {
            eprintln!("{}", no_main_error(&target, &exec.program));
            continue;
        }
        write_dts(&dts_path, &exec);
        watched = exec.watched_files;
        mtime = exec.latest_mtime;
        let _ = running.kill();
        let _ = running.wait();
        running = match start() {
            Ok(child) => child,
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        };
        ended = false;
        println!(
            "  reloaded `{}` & synced `{}`",
            target.display(),
            dts_path.display()
        );
    }
}

/// The error of a program without `main`, whose help shows how a program
/// that has `routes` serves it.
pub(crate) fn no_main_error(target: &Path, program: &CompiledProgram) -> String {
    if program.fn_by_name.contains_key("routes") {
        format!(
            "error: `{}` has no `pub fn main()`; a server is started by `main`\n  = help: serve `routes` from it:\n\n    pub fn main() -> Result<(), Error> !Http {{\n        Http.serve(routes)\n    }}",
            target.display()
        )
    } else {
        format!(
            "error: no `fn main()` entrypoint found in `{}`",
            target.display()
        )
    }
}

fn write_dts(path: &Path, exec: &ExecutableBundle) {
    let dts = emit_typescript_dts(&exec.user_module, &exec.env);
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(path, dts);
}

/// The command `rsc dev` runs the program of `target` with: this `rsc`, with
/// its standard input a pipe that `rsc dev` holds, so the program ends when
/// `rsc dev` does, however it ends.
fn run_dev_program(
    target: &Path,
    static_dir: Option<&Path>,
    database: &str,
) -> Result<std::process::Child, String> {
    let rsc = env::current_exe().map_err(|e| format!("cannot find `rsc` itself: {e}"))?;
    let mut command = std::process::Command::new(rsc);
    command.arg(DEV_PROGRAM);
    if let Some(dir) = static_dir {
        command.arg("--static").arg(dir);
    }
    command
        .arg(target)
        .env("RSC_DATABASE_URL", database)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start the program: {e}"))
}

/// The hidden command a program of `rsc dev` runs under.
const DEV_PROGRAM: &str = "__dev-program";

/// `rsc __dev-program [--static <dir>] <target>`: `rsc run` of `target`
/// for `rsc dev`, ending as soon as its standard input closes.
fn cmd_dev_program(args: &[String]) -> ExitCode {
    let (static_dir, target) = match args {
        [flag, dir, target] if flag == "--static" => (Some(PathBuf::from(dir)), target),
        [target] => (None, target),
        _ => {
            eprintln!("error: `{DEV_PROGRAM}` is started by `rsc dev`");
            return ExitCode::FAILURE;
        }
    };
    if let Some(dir) = static_dir {
        rsc_leafs::fs::set_static_dir(dir);
    }
    WARNINGS_PRINTED.store(true, std::sync::atomic::Ordering::Relaxed);
    std::thread::spawn(|| {
        let mut buffer = [0u8; 64];
        while let Ok(read) = std::io::stdin().read(&mut buffer) {
            if read == 0 {
                break;
            }
        }
        std::process::exit(0);
    });
    cmd_run(Path::new(target))
}

#[cfg(test)]
mod tests {
    use super::uncovered_ranges;
    use std::collections::BTreeSet;

    #[test]
    fn uncovered_ranges_span_the_lines_without_statements_between_them() {
        let lines = BTreeSet::from([3, 5, 8, 9, 12, 20]);
        let lines_run = BTreeSet::from([3, 9]);

        assert_eq!(uncovered_ranges(&lines, &lines_run), "5-8, 12-20");
    }
}

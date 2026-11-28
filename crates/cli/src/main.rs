//! `rsc` — Single-binary CLI for RustScript (`run`, `test`, `check`, `dev`, `doc`, `types`).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime};

use rsc_diagnostics::{Diagnostic, SourceMap, Span};
use rsc_ir::lower_module;
use rsc_leafs::{
    SqlState, attach_std_leafs, emit_typescript_dts, leaf_contract, list_std_leafs,
    preamble_for_imports, serve_http,
};
use rsc_parser::{Module, parse_source};
use rsc_typeck::{TypeEnv, check_module};
use rsc_vm::{CompiledProgram, Value, Vm, compile_program};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return ExitCode::SUCCESS;
    };

    match cmd {
        "check" => cmd_check(&args[1..]),
        "run" => {
            let Some(target) = args.get(1) else {
                eprintln!("error: `rsc run` requires a `.rsx` file or module directory");
                print_usage();
                return ExitCode::FAILURE;
            };
            cmd_run(Path::new(target))
        }
        "test" => {
            let target = args.get(1).map(|s| s.as_str()).unwrap_or(".");
            cmd_test(Path::new(target))
        }
        "dev" => cmd_dev(&args[1..]),
        "doc" => cmd_doc(args.get(1).map(|s| s.as_str())),
        "types" => cmd_types(&args[1..]),
        "-h" | "--help" | "help" => {
            print_usage();
            ExitCode::SUCCESS
        }
        "-V" | "--version" | "version" => {
            println!("rsc 0.1.0");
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
        "RustScript Toolchain (rsc 0.1.0)\n\n\
         USAGE:\n  \
           rsc run <file.rsx|dir>                  Parse, typecheck, and execute `main()` in memory\n  \
           rsc test [file.rsx|dir]                 Run inline `test \"...\"` blocks with deterministic mocks\n  \
           rsc check [--json] [file.rsx|dir]       Typecheck `.rsx` sources without executing\n  \
           rsc dev <file.rsx|dir> [options]        Start live-reload HTTP server + emit `.rsc/types.d.ts`\n  \
           rsc doc [std/sql|std/http|...]          Print compact LLM-ready signatures for a Capability Leaf\n  \
           rsc types [file.rsx|dir] [-o out.d.ts]  Emit TypeScript definitions for `pub struct` / `pub enum`\n\n\
         DEV OPTIONS:\n  \
           --port <PORT>       Port to listen on (default: 3000)\n  \
           --static <DIR>      Optional static frontend asset directory (e.g. ./web/dist)\n  \
           --db <PATH>         SQLite database path or `:memory:` (default: RSC_DATABASE_URL or ./app.db)\n  \
           --dts <PATH>        Output path for synced TypeScript definitions (default: ./.rsc/types.d.ts)"
    );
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
        if name.starts_with('.') || name == "target" || name == "node_modules" {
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
}

struct CheckFailure {
    sm: SourceMap,
    diagnostics: Vec<Diagnostic>,
}

/// Loads `.rsx` file(s), injects deduplicated `std/*` Leaf contracts while keeping exact per-file
/// diagnostic spans, and runs bidirectional typechecking.
fn load_and_check_structured(target: &Path) -> Result<CheckedBundle, Result<CheckFailure, String>> {
    let mut files = Vec::new();
    if let Err(e) = collect_rsx_files(target, &mut files) {
        return Err(Err(e));
    }
    if files.is_empty() {
        return Err(Err(format!("no `.rsx` files found in `{}`", target.display())));
    }

    let mut sm = SourceMap::new();
    let mut user_items = Vec::new();
    let mut all_diags: Vec<Diagnostic> = Vec::new();
    let mut latest_mtime: Option<SystemTime> = None;

    for file_path in &files {
        if let Ok(meta) = fs::metadata(file_path) {
            if let Ok(mtime) = meta.modified() {
                latest_mtime = Some(latest_mtime.map_or(mtime, |cur| cur.max(mtime)));
            }
        }
        let src = match fs::read_to_string(file_path) {
            Ok(s) => s,
            Err(e) => return Err(Err(format!("failed to read `{}`: {e}", file_path.display()))),
        };
        let display = file_path.to_string_lossy().to_string();
        let fid = sm.add_file(display, &src);
        let (module, p_diags) = parse_source(fid, &src);
        all_diags.extend(p_diags);
        user_items.extend(module.items);
    }

    let user_module = Module {
        items: user_items.clone(),
        span: Span::new(0, 0, 0),
    };

    let preamble_src = preamble_for_imports(&user_module);
    let mut full_items = Vec::new();
    if !preamble_src.is_empty() {
        let std_fid = sm.add_file("<std>", &preamble_src);
        let (std_mod, std_diags) = parse_source(std_fid, &preamble_src);
        all_diags.extend(std_diags);
        full_items.extend(std_mod.items);
    }
    full_items.extend(user_items);

    let full_module = Module {
        items: full_items,
        span: Span::new(0, 0, 0),
    };

    if all_diags.is_empty() {
        let (env, tc_diags) = check_module(&full_module);
        if tc_diags.is_empty() {
            return Ok(CheckedBundle {
                user_module,
                full_module,
                env,
                latest_mtime,
            });
        }
        all_diags.extend(tc_diags);
    }

    Err(Ok(CheckFailure {
        sm,
        diagnostics: all_diags,
    }))
}

fn load_and_check(target: &Path) -> Result<CheckedBundle, String> {
    match load_and_check_structured(target) {
        Ok(b) => Ok(b),
        Err(Ok(fail)) => {
            let mut rendered = String::new();
            for d in &fail.diagnostics {
                rendered.push_str(&fail.sm.render(d));
                rendered.push('\n');
            }
            Err(rendered)
        }
        Err(Err(msg)) => Err(msg),
    }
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

    match load_and_check_structured(target) {
        Ok(_) => {
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!(
                "{{\"ok\":true,\"elapsed_ms\":{elapsed_ms:.3},\"diagnostics\":[]}}"
            );
            ExitCode::SUCCESS
        }
        Err(Ok(fail)) => {
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let items: Vec<String> = fail
                .diagnostics
                .iter()
                .map(|d| {
                    let sev = match d.severity {
                        rsc_diagnostics::Severity::Error => "error",
                        rsc_diagnostics::Severity::Warning => "warning",
                    };
                    let (file_name, sl, sc, el, ec) = if let Some(f) = fail.sm.get(d.span.file_id) {
                        let (sl, sc) = f.line_col(d.span.start);
                        let (el, ec) = f.line_col(d.span.end);
                        (f.name.as_str(), sl, sc, el, ec)
                    } else {
                        (target_str, 1, 1, 1, 2)
                    };
                    format!(
                        "{{\"severity\":{},\"phase\":{},\"message\":{},\"file\":{},\"start_line\":{sl},\"start_col\":{sc},\"end_line\":{el},\"end_col\":{ec},\"expected\":{},\"found\":{},\"help\":{}}}",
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
                "{{\"ok\":false,\"elapsed_ms\":{elapsed_ms:.3},\"diagnostics\":[{}]}}",
                items.join(",")
            );
            ExitCode::FAILURE
        }
        Err(Err(err_msg)) => {
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!(
                "{{\"ok\":false,\"elapsed_ms\":{elapsed_ms:.3},\"diagnostics\":[{{\"severity\":\"error\",\"phase\":\"io\",\"message\":{},\"file\":{},\"start_line\":1,\"start_col\":1,\"end_line\":1,\"end_col\":2,\"expected\":null,\"found\":null,\"help\":null}}]}}",
                json_escape(&err_msg),
                json_escape(target_str),
            );
            ExitCode::FAILURE
        }
    }
}

fn cmd_run(target: &Path) -> ExitCode {
    let bundle = match load_and_check(target) {
        Ok(ok) => ok,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    let ir = lower_module(&bundle.full_module, &bundle.env);
    if ir.entry_fn.is_none() {
        eprintln!(
            "error: no `fn main()` entrypoint found in `{}` (use `rsc dev` to serve HTTP `routes`)",
            target.display()
        );
        return ExitCode::FAILURE;
    }

    let sql_state = match open_sql_from_env_or(":memory:") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let compiled = compile_program(&ir);
    let mut vm = Vm::new(compiled);
    attach_std_leafs(&mut vm, sql_state);

    match vm.run_main() {
        Ok(Value::Result { is_ok: false, val }) => {
            eprintln!("runtime error: main() returned Err({})", val.debug_str());
            ExitCode::FAILURE
        }
        Ok(val) => {
            if val != Value::Unit {
                println!("{val}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("runtime error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_test(target: &Path) -> ExitCode {
    let t0 = Instant::now();
    let bundle = match load_and_check(target) {
        Ok(ok) => ok,
        Err(msg) => {
            eprint!("{msg}");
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

    let ir = lower_module(&bundle.full_module, &bundle.env);
    let compiled = compile_program(&ir);
    let mut vm = Vm::new(compiled);
    attach_std_leafs(&mut vm, sql_state);

    let outcomes = vm.run_tests();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut passed = 0usize;
    let mut failed = 0usize;
    for o in &outcomes {
        if o.passed {
            passed += 1;
            println!("  PASS  {}", o.name);
        } else {
            failed += 1;
            println!("  FAIL  {}", o.name);
            if let Some(err) = &o.error {
                for line in err.lines() {
                    println!("        {line}");
                }
            }
        }
    }

    println!(
        "\ntest result: {}. {passed} passed; {failed} failed ({elapsed_ms:.2}ms)",
        if failed == 0 { "ok" } else { "FAILED" }
    );

    if failed == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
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
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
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

struct CachedProgram {
    mtime: Option<SystemTime>,
    program: Arc<CompiledProgram>,
}

fn cmd_dev(args: &[String]) -> ExitCode {
    let Some(first) = args.first() else {
        eprintln!("error: `rsc dev` requires a `.rsx` file or directory");
        print_usage();
        return ExitCode::FAILURE;
    };

    let target = PathBuf::from(first);
    let mut port: u16 = 3000;
    let mut static_dir: Option<PathBuf> = None;
    let mut db_path: Option<String> = None;
    let mut dts_path = PathBuf::from(".rsc/types.d.ts");

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                if let Some(p) = args.get(i + 1).and_then(|v| v.parse::<u16>().ok()) {
                    port = p;
                }
                i += 2;
            }
            "--static" => {
                if let Some(d) = args.get(i + 1) {
                    static_dir = Some(PathBuf::from(d));
                }
                i += 2;
            }
            "--db" => {
                if let Some(d) = args.get(i + 1) {
                    db_path = Some(d.clone());
                }
                i += 2;
            }
            "--dts" => {
                if let Some(d) = args.get(i + 1) {
                    dts_path = PathBuf::from(d);
                }
                i += 2;
            }
            _ => i += 1,
        }
    }

    let t0 = Instant::now();
    let bundle = match load_and_check(&target) {
        Ok(b) => b,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    // Emit initial `.rsc/types.d.ts` automatically!
    let dts = emit_typescript_dts(&bundle.user_module, &bundle.env);
    if let Some(parent) = dts_path.parent() {
        if !parent.as_os_str().is_empty() {
            let _ = fs::create_dir_all(parent);
        }
    }
    let _ = fs::write(&dts_path, dts);

    let ir = lower_module(&bundle.full_module, &bundle.env);
    let compiled = Arc::new(compile_program(&ir));
    if !compiled.fn_by_name.contains_key("routes") {
        eprintln!(
            "error: `{}` does not define `pub fn routes(req: Request) -> Result<Response, Error>`",
            target.display()
        );
        return ExitCode::FAILURE;
    }

    let resolved_db = db_path
        .or_else(|| env::var("RSC_DATABASE_URL").ok())
        .unwrap_or_else(|| "./app.db".to_string());
    let sql_state = match if resolved_db == ":memory:" {
        SqlState::in_memory()
    } else {
        SqlState::open_file(&resolved_db)
    } {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    // Run `boot()` once at startup if defined!
    if compiled.fn_by_name.contains_key("boot") {
        let mut boot_vm = Vm::from_arc(compiled.clone());
        attach_std_leafs(&mut boot_vm, sql_state.clone());
        match boot_vm.call_named("boot", &[]) {
            Ok(Value::Result { is_ok: false, val }) => {
                eprintln!("error: `boot()` returned Err({})", val.debug_str());
                return ExitCode::FAILURE;
            }
            Err(e) => {
                eprintln!("error: `boot()` failed: {e}");
                return ExitCode::FAILURE;
            }
            _ => {}
        }
    }

    let startup_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let addr = format!("127.0.0.1:{port}");
    println!(
        "rsc dev ready in {startup_ms:.2}ms -> http://{addr}\n  \
           module: `{}`\n  \
           sqlite: `{resolved_db}`\n  \
           types:  `{}`",
        target.display(),
        dts_path.display()
    );

    let cache = Arc::new(Mutex::new(CachedProgram {
        mtime: bundle.latest_mtime,
        program: compiled,
    }));

    let target_clone = target.clone();
    let dts_clone = dts_path.clone();
    let sql_clone = sql_state.clone();

    let make_vm = Arc::new(move || -> Result<Vm, String> {
        // Hot-reload on `.rsx` modification time change + re-sync `types.d.ts`!
        let mut files = Vec::new();
        let _ = collect_rsx_files(&target_clone, &mut files);
        let current_mtime = files
            .iter()
            .filter_map(|f| fs::metadata(f).ok()?.modified().ok())
            .max();

        let prog = {
            let mut guard = cache.lock().unwrap();
            if current_mtime != guard.mtime {
                let refreshed = load_and_check(&target_clone)?;
                let refreshed_dts = emit_typescript_dts(&refreshed.user_module, &refreshed.env);
                let _ = fs::write(&dts_clone, refreshed_dts);
                let refreshed_ir = lower_module(&refreshed.full_module, &refreshed.env);
                guard.program = Arc::new(compile_program(&refreshed_ir));
                guard.mtime = refreshed.latest_mtime;
                println!("  reloaded `{}` & synced `{}`", target_clone.display(), dts_clone.display());
            }
            guard.program.clone()
        };

        let mut vm = Vm::from_arc(prog);
        attach_std_leafs(&mut vm, sql_clone.clone());
        Ok(vm)
    });

    if let Err(e) = serve_http(&addr, static_dir, make_vm) {
        eprintln!("server error: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

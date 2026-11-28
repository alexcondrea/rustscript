//! `rsc` — Single-binary CLI for RustScript (`run`, `test`, `check`).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use rsc_diagnostics::{Diagnostic, SourceMap, Span};
use rsc_ir::lower_module;
use rsc_parser::{Module, parse_source};
use rsc_typeck::{TypeEnv, check_module};
use rsc_vm::{Value, Vm, compile_program};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_usage();
        return ExitCode::SUCCESS;
    };

    match cmd {
        "check" => {
            let target = args.get(1).map(|s| s.as_str()).unwrap_or(".");
            cmd_check(Path::new(target))
        }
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
           rsc run <file.rsx|dir>    Parse, typecheck, and execute `main()` in memory\n  \
           rsc test [file.rsx|dir]   Run inline `test \"...\"` blocks with deterministic mocks\n  \
           rsc check [file.rsx|dir]  Typecheck `.rsx` sources without executing"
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

/// Loads one `.rsx` file or merges a folder-module's `.rsx` files while preserving per-file spans!
fn load_and_check(target: &Path) -> Result<(SourceMap, Module, TypeEnv), String> {
    let mut files = Vec::new();
    collect_rsx_files(target, &mut files)?;
    if files.is_empty() {
        return Err(format!("no `.rsx` files found in `{}`", target.display()));
    }

    let mut sm = SourceMap::new();
    let mut combined_items = Vec::new();
    let mut all_diags: Vec<Diagnostic> = Vec::new();

    for file_path in &files {
        let src = fs::read_to_string(file_path)
            .map_err(|e| format!("failed to read `{}`: {e}", file_path.display()))?;
        let display = file_path.to_string_lossy().to_string();
        let fid = sm.add_file(display, &src);
        let (module, p_diags) = parse_source(fid, &src);
        all_diags.extend(p_diags);
        combined_items.extend(module.items);
    }

    let merged = Module {
        items: combined_items,
        span: Span::new(0, 0, 0),
    };

    if all_diags.is_empty() {
        let (env, tc_diags) = check_module(&merged);
        if tc_diags.is_empty() {
            return Ok((sm, merged, env));
        }
        all_diags.extend(tc_diags);
    }

    let mut rendered = String::new();
    for d in &all_diags {
        rendered.push_str(&sm.render(d));
        rendered.push('\n');
    }
    Err(rendered)
}

fn cmd_check(target: &Path) -> ExitCode {
    let t0 = Instant::now();
    match load_and_check(target) {
        Ok((_, module, _)) => {
            let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
            println!(
                "ok: checked {} item(s) in `{}` ({elapsed_ms:.2}ms)",
                module.items.len(),
                target.display()
            );
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprint!("{msg}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_run(target: &Path) -> ExitCode {
    let t0 = Instant::now();
    let (_, module, env) = match load_and_check(target) {
        Ok(ok) => ok,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    let ir = lower_module(&module, &env);
    if ir.entry_fn.is_none() {
        eprintln!(
            "error: no `fn main()` entrypoint found in `{}`",
            target.display()
        );
        return ExitCode::FAILURE;
    }

    let compiled = compile_program(&ir);
    let mut vm = Vm::new(compiled);
    match vm.run_main() {
        Ok(Value::Result { is_ok: false, val }) => {
            eprintln!("runtime error: main() returned Err({})", val.debug_str());
            ExitCode::FAILURE
        }
        Ok(val) => {
            if val != Value::Unit {
                println!("{val}");
            }
            let _ = t0.elapsed();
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
    let (_, module, env) = match load_and_check(target) {
        Ok(ok) => ok,
        Err(msg) => {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
    };

    let ir = lower_module(&module, &env);
    let compiled = compile_program(&ir);
    let mut vm = Vm::new(compiled);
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

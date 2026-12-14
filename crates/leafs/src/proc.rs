//! Native Subprocess Capability Leaf (`std/proc`).
//!
//! An error names the program and the folder; `Http.serve` keeps both from the
//! client, as it keeps the paths of `Fs`.

use std::io::{ErrorKind, Read, Write};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rsc_vm::{
    CapabilityCallCtx, ERROR_KIND_INTERNAL, ERROR_KIND_INVALID, ERROR_KIND_NOT_FOUND,
    HostCapabilityHandler, StructVal, Value,
};

use crate::host_errors::host_error_result_of_kind;
use crate::make_ok_result;

/// How often a run with a timeout looks whether the program has finished.
const POLL_INTERVAL: Duration = Duration::from_millis(5);

/// Builds the host capability handler for `Proc`.
pub fn make_proc_handler() -> HostCapabilityHandler {
    Arc::new(handle_proc)
}

/// What `Proc.run` was asked to do.
struct Run<'a> {
    program: &'a str,
    args: Vec<&'a str>,
    stdin: &'a str,
    dir: &'a str,
    env: Vec<(&'a str, &'a str)>,
    timeout_ms: Option<i64>,
}

fn handle_proc(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "run" => {
            let run = parse_run(args)?;
            if let Some(ms) = run.timeout_ms
                && ms <= 0
            {
                return Err(format!(
                    "`Proc.run` needs a positive timeout in milliseconds, found {ms}"
                ));
            }
            Ok(run_program(&run))
        }
        other => Err(format!("unknown method `Proc.{other}`")),
    }
}

fn parse_run(args: &[Value]) -> Result<Run<'_>, String> {
    let Some(Value::String(program)) = args.first() else {
        return Err("`Proc.run` expects `program: String`".into());
    };
    let mut run = Run {
        program: program.as_str(),
        args: Vec::new(),
        stdin: "",
        dir: ".",
        env: Vec::new(),
        timeout_ms: None,
    };
    match args.get(1) {
        Some(Value::List(items)) => {
            for item in items.iter() {
                let Value::String(arg) = item else {
                    return Err(format!(
                        "`Proc.run` expects `args: List<String>`, got element {item}"
                    ));
                };
                run.args.push(arg.as_str());
            }
        }
        None => {}
        Some(other) => {
            return Err(format!(
                "`Proc.run` expects `args: List<String>`, got {other}"
            ));
        }
    }
    if let Some(Value::String(stdin)) = args.get(2) {
        run.stdin = stdin.as_str();
    }
    if let Some(Value::String(dir)) = args.get(3) {
        run.dir = dir.as_str();
    }
    if let Some(Value::Map(vars)) = args.get(4) {
        for (key, value) in vars.iter() {
            let (Value::String(key), Value::String(value)) = (key, value) else {
                return Err("`Proc.run` expects `env: Map<String, String>`".into());
            };
            run.env.push((key.as_str(), value.as_str()));
        }
    }
    if let Some(Value::Option(Some(ms))) = args.get(5)
        && let Value::Int(ms) = **ms
    {
        run.timeout_ms = Some(ms);
    }
    Ok(run)
}

fn run_program(run: &Run<'_>) -> Value {
    let mut command = Command::new(run.program);
    command
        .args(&run.args)
        .current_dir(run.dir)
        .envs(run.env.iter().copied())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(e) => return spawn_error(run, &e),
    };

    let feeder = child.stdin.take().map(|mut pipe| {
        let input = run.stdin.as_bytes().to_vec();
        std::thread::spawn(move || {
            // A program that stops reading early closes the pipe; what it
            // did not read is not an error of the run.
            let _ = pipe.write_all(&input);
        })
    });
    let stdout = child.stdout.take().map(read_all);
    let stderr = child.stderr.take().map(read_all);

    let status = match wait(&mut child, run.timeout_ms) {
        Ok(Some(status)) => status,
        Ok(None) => {
            let _ = child.kill();
            let _ = child.wait();
            return host_error_result_of_kind(
                format!(
                    "`{}` did not finish within {} ms and was stopped",
                    run.program,
                    run.timeout_ms.unwrap_or_default()
                ),
                ERROR_KIND_INTERNAL,
            );
        }
        Err(e) => {
            return host_error_result_of_kind(
                format!("waiting for `{}` failed: {e}", run.program),
                ERROR_KIND_INTERNAL,
            );
        }
    };
    if let Some(feeder) = feeder {
        let _ = feeder.join();
    }

    let output = Value::Struct(Arc::new(StructVal {
        name: "ProcOutput".to_string(),
        fields: vec![
            (
                "status".to_string(),
                Value::Int(i64::from(status.code().unwrap_or(-1))),
            ),
            ("stdout".to_string(), text(stdout)),
            ("stderr".to_string(), text(stderr)),
        ],
    }));
    make_ok_result(output)
}

/// The status once the program has finished, or `None` when `timeout_ms`
/// passed first.
fn wait(
    child: &mut Child,
    timeout_ms: Option<i64>,
) -> std::io::Result<Option<std::process::ExitStatus>> {
    let Some(ms) = timeout_ms else {
        return child.wait().map(Some);
    };
    let deadline = Instant::now() + Duration::from_millis(ms.unsigned_abs());
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        std::thread::sleep(POLL_INTERVAL);
    }
}

fn read_all(mut pipe: impl Read + Send + 'static) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut data = Vec::new();
        let _ = pipe.read_to_end(&mut data);
        data
    })
}

fn text(reader: Option<JoinHandle<Vec<u8>>>) -> Value {
    let data = reader
        .and_then(|reader| reader.join().ok())
        .unwrap_or_default();
    Value::String(Arc::new(String::from_utf8_lossy(&data).into_owned()))
}

fn spawn_error(run: &Run<'_>, error: &std::io::Error) -> Value {
    match error.kind() {
        ErrorKind::NotFound if !std::path::Path::new(run.dir).is_dir() => {
            host_error_result_of_kind(
                format!(
                    "the folder `{}` to run `{}` in does not exist",
                    run.dir, run.program
                ),
                ERROR_KIND_NOT_FOUND,
            )
        }
        ErrorKind::NotFound => host_error_result_of_kind(
            format!("program `{}` not found", run.program),
            ERROR_KIND_NOT_FOUND,
        ),
        ErrorKind::PermissionDenied => host_error_result_of_kind(
            format!("program `{}` cannot be run: permission denied", run.program),
            ERROR_KIND_INVALID,
        ),
        _ => host_error_result_of_kind(
            format!("program `{}` could not be started: {error}", run.program),
            ERROR_KIND_INTERNAL,
        ),
    }
}

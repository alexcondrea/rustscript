//! Native Filesystem Capability Leaf (`std/fs`).
//!
//! An error names the path and has the kind of what went wrong: a missing
//! file or folder is `NotFound`, one that is already there `Conflict`, a
//! text file that is not UTF-8 `Invalid`, anything else `Internal`. The
//! path stays on the server: `Http.serve` answers such an error passed on
//! from its handler with the text of its status and logs the message.

use std::io::{ErrorKind, Write};
use std::path::Path;
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use rand::Rng;
use rsc_vm::{
    CapabilityCallCtx, ERROR_KIND_CONFLICT, ERROR_KIND_INTERNAL, ERROR_KIND_INVALID,
    ERROR_KIND_NOT_FOUND, HostCapabilityHandler, StructVal, Value,
};

use crate::host_errors::host_error_result_of_kind;
use crate::make_ok_result;

/// How many names `create_temp_dir` and `create_temp_file` try before they
/// give up.
const TEMP_NAME_ATTEMPTS: usize = 100;

static STATIC_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

/// Sets the folder `Fs.read_static` reads from: the `--static` folder of
/// `rsc dev` or the one bundled into a built executable.
pub fn set_static_dir(dir: std::path::PathBuf) {
    let _ = STATIC_DIR.set(dir);
}

static STATIC_NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Sets the folder bundled into a built executable, which `rsc build
/// --static` was given as `name`: `Fs.read_static` reads from it, and so
/// does `Http.static_file` of the folder `name`.
pub fn set_bundled_static_dir(dir: std::path::PathBuf, name: String) {
    set_static_dir(dir);
    let _ = STATIC_NAME.set(name);
}

/// The folder `Http.static_file` reads for `dir`: the bundled copy when
/// `dir` names the folder that was bundled, otherwise `dir` itself.
pub(crate) fn folder_of(dir: &str) -> std::path::PathBuf {
    let shown = |path: &str| {
        path.trim_start_matches("./")
            .trim_end_matches('/')
            .to_string()
    };
    match (STATIC_NAME.get(), STATIC_DIR.get()) {
        (Some(name), Some(bundled)) if !name.is_empty() && shown(name) == shown(dir) => {
            bundled.clone()
        }
        _ => std::path::PathBuf::from(dir),
    }
}

/// Builds the host capability handler for `Fs`.
pub fn make_fs_handler() -> HostCapabilityHandler {
    Arc::new(handle_fs)
}

fn handle_fs(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let method = ctx.method;
    let path = |index: usize| match args.get(index) {
        Some(Value::String(path)) => Ok(path.as_str()),
        _ => Err(format!("`Fs.{method}` expects a `String` path")),
    };
    match method {
        "read_text" => {
            let path = path(0)?;
            Ok(match std::fs::read(path) {
                Ok(data) => match String::from_utf8(data) {
                    Ok(text) => make_ok_result(Value::String(Arc::new(text))),
                    Err(_) => host_error_result_of_kind(
                        format!("`{path}` is not UTF-8 text; read it with `Fs.read_bytes`"),
                        ERROR_KIND_INVALID,
                    ),
                },
                Err(e) => io_error(path, &e),
            })
        }
        "read_bytes" => {
            let path = path(0)?;
            Ok(answer(path, std::fs::read(path), |data| {
                Value::Bytes(Arc::new(data))
            }))
        }
        "write_text" | "write_bytes" => {
            let path = path(0)?;
            let data: &[u8] = match args.get(1) {
                Some(Value::String(text)) => text.as_bytes(),
                Some(Value::Bytes(data)) => data.as_slice(),
                _ => return Err(format!("`Fs.{method}` expects the content to write")),
            };
            let append = matches!(args.get(2), Some(Value::Bool(true)));
            Ok(answer(path, write(path, data, append), |()| Value::Unit))
        }
        "exists" => Ok(Value::Bool(Path::new(path(0)?).exists())),
        "metadata" => {
            let path = path(0)?;
            Ok(answer(path, std::fs::metadata(path), |meta| {
                file_info(&meta)
            }))
        }
        "set_mode" => {
            let path = path(0)?;
            let Some(Value::Int(mode)) = args.get(1) else {
                return Err("`Fs.set_mode` expects `mode: Int`".into());
            };
            let Ok(mode) = u32::try_from(*mode)
                .map_err(|_| ())
                .and_then(|mode| if mode <= 0o7777 { Ok(mode) } else { Err(()) })
            else {
                return Err(format!(
                    "`Fs.set_mode` requires `mode >= 0 && mode <= 4095`: a mode is permission bits from 0 to 4095 (octal 7777), found {mode}"
                ));
            };
            Ok(answer(path, set_mode(path, mode), |()| Value::Unit))
        }
        "link" => {
            let (target, link) = (path(0)?, path(1)?);
            Ok(answer(link, symlink(target, link), |()| Value::Unit))
        }
        "read_link" => {
            let path = path(0)?;
            Ok(match std::fs::symlink_metadata(path) {
                Ok(meta) if !meta.file_type().is_symlink() => host_error_result_of_kind(
                    format!("`{path}` is not a symbolic link"),
                    ERROR_KIND_INVALID,
                ),
                _ => answer(path, std::fs::read_link(path), |target| {
                    text(target.to_string_lossy().into_owned())
                }),
            })
        }
        "read_static" => Ok(read_static(path(0)?)),
        "list_dir" => {
            let path = path(0)?;
            Ok(answer(path, read_sorted_dir(path), texts))
        }
        "walk" => {
            let path = path(0)?;
            let mut found = Vec::new();
            let walked = walk(Path::new(path), "", &mut found).map(|()| {
                found.sort();
                found
            });
            Ok(answer(path, walked, texts))
        }
        "create_dir_all" => {
            let path = path(0)?;
            Ok(answer(path, std::fs::create_dir_all(path), |()| {
                Value::Unit
            }))
        }
        "remove" => {
            let path = path(0)?;
            let target = Path::new(path);
            let removed = match std::fs::symlink_metadata(target) {
                Ok(meta) if meta.is_dir() => std::fs::remove_dir_all(target),
                Ok(_) => std::fs::remove_file(target),
                Err(e) => Err(e),
            };
            Ok(answer(path, removed, |()| Value::Unit))
        }
        "rename" => {
            let (from, to) = (path(0)?, path(1)?);
            Ok(answer(from, std::fs::rename(from, to), |()| Value::Unit))
        }
        "copy" => {
            let (from, to) = (path(0)?, path(1)?);
            if Path::new(from).is_dir() {
                return Ok(host_error_result_of_kind(
                    format!("`{from}` is a folder; `Fs.copy` copies a file"),
                    ERROR_KIND_INVALID,
                ));
            }
            Ok(answer(from, std::fs::copy(from, to), |_| Value::Unit))
        }
        "temp_dir" => Ok(text(std::env::temp_dir().to_string_lossy().into_owned())),
        "create_temp_dir" => Ok(create_temp(|path| {
            let mut builder = std::fs::DirBuilder::new();
            #[cfg(unix)]
            std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
            builder.create(path)
        })),
        "create_temp_file" => Ok(create_temp(|path| {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options.open(path).map(|_| ())
        })),
        other => Err(format!("unknown method `Fs.{other}`")),
    }
}

fn text(value: String) -> Value {
    Value::String(Arc::new(value))
}

fn texts(values: Vec<String>) -> Value {
    Value::List(Arc::new(values.into_iter().map(text).collect()))
}

/// `Ok` of what `ok` makes of the value, or the error about `path`.
fn answer<T>(path: &str, result: std::io::Result<T>, ok: impl FnOnce(T) -> Value) -> Value {
    match result {
        Ok(value) => make_ok_result(ok(value)),
        Err(e) => io_error(path, &e),
    }
}

/// `Err(Error)` about `path`, with the kind of `error`.
fn io_error(path: &str, error: &std::io::Error) -> Value {
    let kind = match error.kind() {
        ErrorKind::NotFound => ERROR_KIND_NOT_FOUND,
        ErrorKind::AlreadyExists | ErrorKind::DirectoryNotEmpty => ERROR_KIND_CONFLICT,
        ErrorKind::InvalidInput
        | ErrorKind::InvalidFilename
        | ErrorKind::NotADirectory
        | ErrorKind::IsADirectory => ERROR_KIND_INVALID,
        _ => ERROR_KIND_INTERNAL,
    };
    host_error_result_of_kind(format!("`{path}`: {}", describe(error)), kind)
}

/// The error without the number the operating system gives it.
fn describe(error: &std::io::Error) -> String {
    let full = error.to_string();
    match full.find(" (os error") {
        Some(at) => full[..at].to_string(),
        None => full,
    }
}

fn write(path: &str, data: &[u8], append: bool) -> std::io::Result<()> {
    if !append {
        return std::fs::write(path, data);
    }
    std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)?
        .write_all(data)
}

fn read_static(path: &str) -> Value {
    let Some(dir) = STATIC_DIR.get() else {
        return host_error_result_of_kind(
            format!(
                "`{path}`: the program has no static folder; serve it with `rsc dev --static <dir>` or bundle it with `rsc build --static <dir>`"
            ),
            ERROR_KIND_NOT_FOUND,
        );
    };
    let relative = match crate::http::sanitize_rel_path(path) {
        Some(relative) if !relative.as_os_str().is_empty() && !path.starts_with('/') => relative,
        _ => {
            return host_error_result_of_kind(
                format!("`{path}` is not a path inside the static folder"),
                ERROR_KIND_INVALID,
            );
        }
    };
    let inside = std::fs::canonicalize(dir).and_then(|dir| {
        let target = std::fs::canonicalize(dir.join(&relative))?;
        if target.starts_with(&dir) {
            Ok(target)
        } else {
            Err(std::io::Error::new(
                ErrorKind::NotFound,
                "the path leaves the static folder",
            ))
        }
    });
    answer(path, inside.and_then(std::fs::read), |data| {
        Value::Bytes(Arc::new(data))
    })
}

#[cfg(unix)]
fn set_mode(path: &str, mode: u32) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn set_mode(_path: &str, _mode: u32) -> std::io::Result<()> {
    Err(std::io::Error::new(
        ErrorKind::Unsupported,
        "permission bits are set on Unix only",
    ))
}

#[cfg(unix)]
fn symlink(target: &str, link: &str) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(not(unix))]
fn symlink(_target: &str, _link: &str) -> std::io::Result<()> {
    Err(std::io::Error::new(
        ErrorKind::Unsupported,
        "symbolic links are made on Unix only",
    ))
}

#[cfg(unix)]
fn mode_of(meta: &std::fs::Metadata) -> i64 {
    use std::os::unix::fs::PermissionsExt;
    i64::from(meta.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn mode_of(meta: &std::fs::Metadata) -> i64 {
    if meta.permissions().readonly() {
        0o444
    } else {
        0o666
    }
}

fn file_info(meta: &std::fs::Metadata) -> Value {
    let modified = meta
        .modified()
        .map(|at| match at.duration_since(UNIX_EPOCH) {
            Ok(after) => after.as_nanos() as i128,
            Err(before) => -(before.duration().as_nanos() as i128),
        })
        .unwrap_or(0);
    let size = if meta.is_dir() { 0 } else { meta.len() };
    Value::Struct(Arc::new(StructVal {
        name: "FileInfo".to_string(),
        fields: vec![
            (
                "size".to_string(),
                Value::Int(i64::try_from(size).unwrap_or(i64::MAX)),
            ),
            ("modified".to_string(), Value::DateTime(modified)),
            ("is_dir".to_string(), Value::Bool(meta.is_dir())),
            ("mode".to_string(), Value::Int(mode_of(meta))),
        ],
    }))
}

fn read_sorted_dir(path: &str) -> std::io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        names.push(entry.file_name().to_string_lossy().into_owned());
    }
    names.sort();
    Ok(names)
}

/// Adds every path below `dir` to `found`, each after `prefix`. A link to
/// a folder is listed and not followed, so a loop of links ends.
fn walk(dir: &Path, prefix: &str, found: &mut Vec<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = format!("{prefix}{name}");
        let is_dir = entry.file_type()?.is_dir();
        found.push(relative.clone());
        if is_dir {
            walk(&entry.path(), &format!("{relative}/"), found)?;
        }
    }
    Ok(())
}

/// A new path in the temporary folder, made by `create`, which fails when
/// the path is already there.
fn create_temp(create: impl Fn(&Path) -> std::io::Result<()>) -> Value {
    let dir = std::env::temp_dir();
    let mut rng = rand::thread_rng();
    for _ in 0..TEMP_NAME_ATTEMPTS {
        let name = format!("rsc-{:016x}", rng.r#gen::<u64>());
        let path = dir.join(name);
        match create(&path) {
            Ok(()) => return make_ok_result(text(path.to_string_lossy().into_owned())),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return io_error(&dir.to_string_lossy(), &e),
        }
    }
    host_error_result_of_kind(
        format!(
            "no free name for a temporary file or folder in `{}`",
            dir.display()
        ),
        ERROR_KIND_INTERNAL,
    )
}

//! Native Environment Capability Leaf (`std/env`).

use std::io::{BufRead, Read};
use std::sync::{Arc, OnceLock};

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

use crate::{make_error_result, make_ok_result};

mod users;

use users::{GroupEntry, Key, UserEntry};

static PROGRAM_ARGS: OnceLock<Vec<String>> = OnceLock::new();

/// Sets what `Env.args()` answers: the arguments of the program, without the
/// command that started it. Without a call it answers `[]`.
pub fn set_program_args(args: Vec<String>) {
    let _ = PROGRAM_ARGS.set(args);
}

/// Builds the host capability handler for `Env`.
pub fn make_env_handler() -> HostCapabilityHandler {
    Arc::new(handle_env)
}

fn handle_env(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "get" => {
            let Some(Value::String(key)) = args.first() else {
                return Err("`Env.get` expects `key: String`".into());
            };
            let opt = std::env::var(key.as_str())
                .ok()
                .map(|val| Box::new(Value::String(Arc::new(val))));
            Ok(Value::Option(opt))
        }
        "require" => {
            let Some(Value::String(key)) = args.first() else {
                return Err("`Env.require` expects `key: String`".into());
            };
            match std::env::var(key.as_str()) {
                Ok(val) => Ok(make_ok_result(Value::String(Arc::new(val)))),
                Err(_) => Ok(make_error_result(format!(
                    "missing required environment variable: {key}"
                ))),
            }
        }
        "args" => {
            let values = PROGRAM_ARGS
                .get()
                .into_iter()
                .flatten()
                .map(|arg| Value::String(Arc::new(arg.clone())))
                .collect();
            Ok(Value::List(Arc::new(values)))
        }
        "cwd" => match std::env::current_dir() {
            Ok(dir) => Ok(make_ok_result(Value::String(Arc::new(
                dir.to_string_lossy().into_owned(),
            )))),
            Err(e) => Ok(make_error_result(e.to_string())),
        },
        "home_dir" => Ok(
            match std::env::home_dir().filter(|dir| !dir.as_os_str().is_empty()) {
                Some(dir) => {
                    make_ok_result(Value::String(Arc::new(dir.to_string_lossy().into_owned())))
                }
                None => crate::std_error_result_of_kind(
                    "the user running the program has no home folder".into(),
                    rsc_vm::ERROR_KIND_NOT_FOUND,
                ),
            },
        ),
        "user_name" => Ok(match user_name() {
            Some(name) => make_ok_result(Value::String(Arc::new(name))),
            None => crate::std_error_result_of_kind(
                "the system knows no name for the user running the program".into(),
                rsc_vm::ERROR_KIND_NOT_FOUND,
            ),
        }),
        "user_id" | "group_id" => Ok(match numeric_id(ctx.method == "user_id") {
            Some(id) => make_ok_result(Value::Int(id)),
            None => crate::std_error_result_of_kind(
                "this system has no numeric user and group ids".into(),
                rsc_vm::ERROR_KIND_NOT_FOUND,
            ),
        }),
        "lookup_user" | "lookup_user_by_id" | "lookup_group" | "lookup_group_by_id" => {
            lookup(ctx.method, args)
        }
        "group_ids" => Ok(match users::group_ids() {
            Ok(Some(ids)) => make_ok_result(Value::List(Arc::new(
                ids.into_iter().map(Value::Int).collect(),
            ))),
            Ok(None) => crate::std_error_result_of_kind(
                "the system knows no groups of the user running the program".into(),
                rsc_vm::ERROR_KIND_NOT_FOUND,
            ),
            Err(e) => make_error_result(format!("reading the groups of the user failed: {e}")),
        }),
        "hostname" => Ok(match hostname::get() {
            Ok(name) => {
                make_ok_result(Value::String(Arc::new(name.to_string_lossy().into_owned())))
            }
            Err(e) => make_error_result(format!("reading the name of the machine failed: {e}")),
        }),
        "read_line" => {
            let mut line = String::new();
            match std::io::stdin().lock().read_line(&mut line) {
                Ok(0) | Err(_) => Ok(Value::Option(None)),
                Ok(_) => {
                    if line.ends_with('\n') {
                        line.pop();
                        if line.ends_with('\r') {
                            line.pop();
                        }
                    }
                    Ok(Value::Option(Some(Box::new(Value::String(Arc::new(line))))))
                }
            }
        }
        "read_input" => {
            let mut data = Vec::new();
            if let Err(e) = std::io::stdin().lock().read_to_end(&mut data) {
                return Ok(make_error_result(format!(
                    "reading the standard input failed: {e}"
                )));
            }
            Ok(match String::from_utf8(data) {
                Ok(text) => make_ok_result(Value::String(Arc::new(text))),
                Err(_) => crate::std_error_result_of_kind(
                    "the standard input is not UTF-8 text".into(),
                    rsc_vm::ERROR_KIND_INVALID,
                ),
            })
        }
        "exit" => match args.first() {
            Some(Value::Int(status)) => match u8::try_from(*status) {
                Ok(status) => Err(rsc_diagnostics::exit_requested(status)),
                Err(_) => Err(format!(
                    "`Env.exit` requires `status >= 0 && status <= 255`: an exit status runs from 0 to 255, found {status}"
                )),
            },
            _ => Err("`Env.exit` expects `status: Int`".into()),
        },
        other => Err(format!("unknown method `Env.{other}`")),
    }
}

/// The effective user id, or with `user` false the effective group id.
fn numeric_id(user: bool) -> Option<i64> {
    #[cfg(unix)]
    {
        // SAFETY: `geteuid` and `getegid` take nothing and cannot fail.
        let id = unsafe {
            if user {
                libc::geteuid()
            } else {
                libc::getegid()
            }
        };
        Some(i64::from(id))
    }
    #[cfg(not(unix))]
    {
        let _ = user;
        None
    }
}

/// The login name of the effective user from the user database, else
/// `$USER`, `$LOGNAME` or `%USERNAME%`.
fn user_name() -> Option<String> {
    #[cfg(unix)]
    if let Some(name) = user_name_from_database() {
        return Some(name);
    }
    ["USER", "LOGNAME", "USERNAME"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|name| !name.is_empty()))
}

#[cfg(unix)]
fn user_name_from_database() -> Option<String> {
    // SAFETY: `geteuid` takes nothing and cannot fail.
    let euid = unsafe { libc::geteuid() };
    users::user(Key::Id(i64::from(euid)))
        .ok()
        .flatten()
        .map(|user| user.name)
        .filter(|name| !name.is_empty())
}

/// `Env.lookup_user(name)`, `lookup_user_by_id(id)`, `lookup_group(name)`
/// and `lookup_group_by_id(id)`: the entry, or `NotFound`.
fn lookup(method: &str, args: &[Value]) -> Result<Value, String> {
    let (key, shown) = match (method, args.first()) {
        ("lookup_user" | "lookup_group", Some(Value::String(name))) => {
            (Key::Name(name.as_str()), format!("named `{name}`"))
        }
        ("lookup_user_by_id" | "lookup_group_by_id", Some(Value::Int(id))) => {
            (Key::Id(*id), format!("with the id {id}"))
        }
        (_, _) if method.ends_with("_by_id") => {
            return Err(format!("`Env.{method}` expects `id: Int`"));
        }
        (_, _) => return Err(format!("`Env.{method}` expects `name: String`")),
    };
    let found = if method.starts_with("lookup_user") {
        users::user(key).map(|user| user.map(user_value))
    } else {
        users::group(key).map(|group| group.map(group_value))
    };
    let what = if method.starts_with("lookup_user") {
        "user"
    } else {
        "group"
    };
    Ok(match found {
        Ok(Some(value)) => make_ok_result(value),
        Ok(None) => crate::std_error_result_of_kind(
            format!("the system knows no {what} {shown}"),
            rsc_vm::ERROR_KIND_NOT_FOUND,
        ),
        Err(e) => make_error_result(format!("looking up the {what} {shown} failed: {e}")),
    })
}

fn user_value(user: UserEntry) -> Value {
    let text = |s: String| Value::String(Arc::new(s));
    Value::Struct(Arc::new(rsc_vm::StructVal {
        name: "UserInfo".to_string(),
        fields: vec![
            ("name".to_string(), text(user.name)),
            ("id".to_string(), Value::Int(user.id)),
            ("group_id".to_string(), Value::Int(user.group_id)),
            ("full_name".to_string(), text(user.full_name)),
            ("home_dir".to_string(), text(user.home_dir)),
        ],
    }))
}

fn group_value(group: GroupEntry) -> Value {
    Value::Struct(Arc::new(rsc_vm::StructVal {
        name: "GroupInfo".to_string(),
        fields: vec![
            ("name".to_string(), Value::String(Arc::new(group.name))),
            ("id".to_string(), Value::Int(group.id)),
        ],
    }))
}

/// Builds the handler of the functions of `std/env`: `env::parse_args`.
pub fn make_env_functions_handler() -> HostCapabilityHandler {
    Arc::new(handle_env_functions)
}

fn handle_env_functions(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match (ctx.method, args) {
        ("parse_args", [Value::List(items)]) => {
            let words = items
                .iter()
                .map(|item| match item {
                    Value::String(word) => Ok(word.as_str().to_string()),
                    other => Err(format!(
                        "`env::parse_args` expects `List<String>`, got {other}"
                    )),
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok(match parse_args(&words) {
                Ok(parsed) => make_ok_result(parsed.into_value()),
                Err(message) => {
                    crate::std_error_result_of_kind(message, rsc_vm::ERROR_KIND_INVALID)
                }
            })
        }
        (other, _) => Err(format!("unknown function `env::{other}`")),
    }
}

#[derive(Debug, Default, PartialEq)]
struct ParsedArgs {
    flags: Vec<(String, String)>,
    positional: Vec<String>,
}

impl ParsedArgs {
    fn into_value(self) -> Value {
        let text = |s: String| Value::String(Arc::new(s));
        Value::Struct(Arc::new(rsc_vm::StructVal {
            name: "Args".to_string(),
            fields: vec![
                (
                    "flags".to_string(),
                    Value::Map(Arc::new(rsc_vm::map_keeping_first(
                        self.flags.into_iter().map(|(k, v)| (text(k), text(v))),
                    ))),
                ),
                (
                    "positional".to_string(),
                    Value::List(Arc::new(self.positional.into_iter().map(text).collect())),
                ),
            ],
        }))
    }
}

/// `--name=value` and `--name` (`"true"`) are flags; after `--` every
/// argument is positional, as are `-` and negative numbers.
fn parse_args(words: &[String]) -> Result<ParsedArgs, String> {
    let mut parsed = ParsedArgs::default();
    let mut rest = words.iter();
    while let Some(word) = rest.next() {
        if word == "--" {
            parsed.positional.extend(rest.cloned());
            break;
        }
        if let Some(flag) = word.strip_prefix("--") {
            let (name, value) = flag.split_once('=').unwrap_or((flag, "true"));
            if name.is_empty() || name.starts_with('-') {
                return Err(format!(
                    "`{word}` names no flag; write a flag as `--name` or `--name=value`"
                ));
            }
            if parsed.flags.iter().any(|(seen, _)| seen == name) {
                return Err(format!("`--{name}` is given twice"));
            }
            parsed.flags.push((name.to_string(), value.to_string()));
        } else if word.len() > 1 && word.starts_with('-') && word.parse::<f64>().is_err() {
            return Err(format!(
                "`{word}`: write a flag as `--name` or `--name=value`; put `--` before an argument that starts with `-`"
            ));
        } else {
            parsed.positional.push(word.clone());
        }
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| (*item).to_string()).collect()
    }

    #[test]
    fn flags_and_positional_arguments_are_told_apart() {
        let parsed = parse_args(&words(&[
            "in.txt",
            "--port=80",
            "--verbose",
            "-5",
            "--",
            "--raw",
        ]));

        assert_eq!(
            parsed,
            Ok(ParsedArgs {
                flags: vec![
                    ("port".to_string(), "80".to_string()),
                    ("verbose".to_string(), "true".to_string())
                ],
                positional: words(&["in.txt", "-5", "--raw"]),
            })
        );
    }

    #[test]
    fn a_short_flag_is_refused() {
        assert_eq!(
            parse_args(&words(&["-v"])),
            Err("`-v`: write a flag as `--name` or `--name=value`; put `--` before an argument that starts with `-`".to_string())
        );
    }
}

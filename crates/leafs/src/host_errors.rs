//! Errors that name what is on the machine: a path of `Fs`, a program or a
//! folder of `Proc`. The program reads the whole message; `rsc dev`, which
//! answers an `Err` of `routes` by its kind, sends the client a fixed text
//! for one of these and writes the message to its log.
//!
//! The mark is the message itself: the `String` a leaf made, shared by every
//! copy of the error (`?`, `Error { ...error }`, another thread). A message
//! the program writes, even one built from the leaf's, is a new `String` and
//! goes to the client as it is.

use std::sync::{Arc, Mutex, Weak};

use rsc_vm::{EnumData, EnumVal, StructVal, Value};

/// Past this many marks the dead ones are dropped.
const PRUNE_AT: usize = 256;

static MARKED: Mutex<Vec<Weak<String>>> = Mutex::new(Vec::new());

/// `Err(Error { message, kind })` whose message the server keeps from the
/// client.
pub(crate) fn host_error_result_of_kind(message: String, kind: &str) -> Value {
    let message = Arc::new(message);
    let mut marked = MARKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if marked.len() >= PRUNE_AT {
        marked.retain(|mark| mark.strong_count() > 0);
    }
    marked.push(Arc::downgrade(&message));
    drop(marked);
    Value::Result {
        is_ok: false,
        val: Box::new(Value::Struct(Arc::new(StructVal {
            name: "Error".to_string(),
            fields: vec![
                ("message".to_string(), Value::String(message)),
                (
                    "kind".to_string(),
                    Value::Enum(Arc::new(EnumVal {
                        enum_name: "ErrorKind".to_string(),
                        variant: kind.to_string(),
                        data: EnumData::Unit,
                    })),
                ),
            ],
        }))),
    }
}

/// Whether `message` is one a leaf marked as naming the machine. A mark
/// keeps its allocation alive, so an equal address is the same `String`.
pub(crate) fn names_the_host(message: &Arc<String>) -> bool {
    let marked = MARKED
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    marked
        .iter()
        .any(|mark| mark.strong_count() > 0 && std::ptr::eq(mark.as_ptr(), Arc::as_ptr(message)))
}

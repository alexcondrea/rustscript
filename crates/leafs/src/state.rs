//! Native State Capability Leaf (`std/state`): values kept by name for the
//! whole process, shared by every request of the server and every
//! `concurrent` task. The VM runs the functions of `update` and
//! `get_or_init`; the leaf keeps a name claimed while one runs, so two
//! changes of a name never interleave.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, LazyLock, Mutex, MutexGuard};

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

#[derive(Default)]
struct Slot {
    value: Option<Value>,
    claimed: bool,
}

#[derive(Default)]
struct Store {
    slots: Mutex<HashMap<String, Slot>>,
    released: Condvar,
}

static STORE: LazyLock<Store> = LazyLock::new(Store::default);

impl Store {
    fn lock(&self) -> MutexGuard<'_, HashMap<String, Slot>> {
        self.slots
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The slots once `name` is not claimed.
    fn lock_unclaimed(&self, name: &str) -> MutexGuard<'_, HashMap<String, Slot>> {
        let mut slots = self.lock();
        while slots.get(name).is_some_and(|slot| slot.claimed) {
            slots = self
                .released
                .wait(slots)
                .unwrap_or_else(|poisoned| poisoned.into_inner());
        }
        slots
    }
}

pub fn make_state_handler() -> HostCapabilityHandler {
    Arc::new(handle_state)
}

fn handle_state(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let Some(Value::String(name)) = args.first() else {
        return Err(format!("`State.{}` expects `name: String`", ctx.method));
    };
    let name = name.as_str();
    match (ctx.method, args) {
        ("get", [_]) => Ok(Value::Option(
            STORE
                .lock()
                .get(name)
                .and_then(|slot| slot.value.clone())
                .map(Box::new),
        )),
        ("set", [_, value]) => {
            let mut slots = STORE.lock_unclaimed(name);
            slots.entry(name.to_string()).or_default().value = Some(value.clone());
            Ok(Value::Unit)
        }
        ("claim", [_]) => {
            let mut slots = STORE.lock_unclaimed(name);
            let slot = slots.entry(name.to_string()).or_default();
            slot.claimed = true;
            Ok(Value::Option(slot.value.clone().map(Box::new)))
        }
        ("release", [_, Value::Option(value)]) => {
            let mut slots = STORE.lock();
            let slot = slots.entry(name.to_string()).or_default();
            if let Some(value) = value {
                slot.value = Some((**value).clone());
            }
            slot.claimed = false;
            drop(slots);
            STORE.released.notify_all();
            Ok(Value::Unit)
        }
        (other, _) => Err(format!("unknown method `State.{other}` or wrong arguments")),
    }
}

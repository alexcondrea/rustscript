//! Native Random Capability Leaf (`std/random`): every number comes from a
//! cryptographically secure generator (ChaCha, seeded and reseeded from the
//! operating system), so one source serves games, sampling and secrets alike.

use std::sync::Arc;

use rand::Rng;
use rand::seq::SliceRandom;
use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

pub fn make_random_handler() -> HostCapabilityHandler {
    Arc::new(handle_random)
}

fn handle_random(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match (ctx.method, args) {
        ("int", [Value::Int(start), Value::Int(end)]) => {
            if end <= start {
                return Err(format!(
                    "`Random.int` needs `end` greater than `start`, found {start}..{end}"
                ));
            }
            Ok(Value::Int(rand::thread_rng().gen_range(*start..*end)))
        }
        ("float", []) => Ok(Value::Float(rand::thread_rng().r#gen::<f64>())),
        ("choice", [Value::List(items)]) => Ok(Value::Option(
            items
                .choose(&mut rand::thread_rng())
                .map(|item| Box::new(item.clone())),
        )),
        ("shuffle", [Value::List(items)]) => {
            let mut shuffled = items.as_ref().clone();
            shuffled.shuffle(&mut rand::thread_rng());
            Ok(Value::List(Arc::new(shuffled)))
        }
        ("bytes", [Value::Int(count)]) => {
            let Some(count) = usize::try_from(*count).ok().filter(|n| *n <= 1 << 30) else {
                return Err(format!(
                    "`Random.bytes` requires `count >= 0 && count <= 1073741824`: `count` is the number of bytes to make, from 0 up to 1073741824 (1 GiB), found {count}"
                ));
            };
            let mut data = vec![0u8; count];
            rand::thread_rng().fill(data.as_mut_slice());
            Ok(Value::Bytes(Arc::new(data)))
        }
        (other, _) => Err(format!(
            "unknown method `Random.{other}` or wrong arguments"
        )),
    }
}

//! Native Random Capability Leaf (`std/random`): every number comes from the
//! operating system's cryptographically secure generator, so one source
//! serves games, sampling and secrets alike.

use std::sync::Arc;

use rand::Rng;
use rand::rngs::OsRng;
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
            Ok(Value::Int(OsRng.gen_range(*start..*end)))
        }
        ("float", []) => Ok(Value::Float(OsRng.r#gen::<f64>())),
        ("shuffle", [Value::List(items)]) => {
            let mut shuffled = items.as_ref().clone();
            shuffled.shuffle(&mut OsRng);
            Ok(Value::List(Arc::new(shuffled)))
        }
        (other, _) => Err(format!(
            "unknown method `Random.{other}` or wrong arguments"
        )),
    }
}

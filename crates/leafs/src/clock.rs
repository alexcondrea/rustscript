//! Native Clock Capability Leaf (`std/clock`).

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// What `Clock.monotonic()` counts from: the first time it is asked.
static START: OnceLock<Instant> = OnceLock::new();

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

/// Builds the host capability handler for `Clock`.
pub fn make_clock_handler() -> HostCapabilityHandler {
    Arc::new(handle_clock)
}

fn handle_clock(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "now" => {
            let since = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            Ok(Value::DateTime(since as i128))
        }
        "unix_ms" => {
            let ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as i64;
            Ok(Value::Int(ms))
        }
        "sleep_ms" => {
            let Some(Value::Int(ms)) = args.first() else {
                return Err("`Clock.sleep_ms` expects `ms: Int`".into());
            };
            let clamped = (*ms).max(0) as u64;
            std::thread::sleep(Duration::from_millis(clamped));
            Ok(Value::Unit)
        }
        "monotonic" => {
            let since = START.get_or_init(Instant::now).elapsed().as_nanos();
            Ok(Value::Duration(i64::try_from(since).unwrap_or(i64::MAX)))
        }
        "local_zone" => Ok(Value::Zone(rsc_vm::time::system_zone())),
        other => Err(format!("unknown method `Clock.{other}`")),
    }
}

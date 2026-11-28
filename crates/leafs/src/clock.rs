//! Native Clock Capability Leaf (`std/clock`).

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

/// Builds the host capability handler for `Clock`.
pub fn make_clock_handler() -> HostCapabilityHandler {
    Arc::new(handle_clock)
}

fn handle_clock(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match ctx.method {
        "now" => {
            let secs = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64;
            Ok(Value::DateTime(secs))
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
        other => Err(format!("unknown method `Clock.{other}`")),
    }
}

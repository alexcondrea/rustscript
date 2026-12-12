//! The functions of `std/math`; its `Float` and `Int` methods are in the VM.

use std::sync::Arc;

use rsc_vm::{CapabilityCallCtx, HostCapabilityHandler, Value};

pub fn make_math_handler() -> HostCapabilityHandler {
    Arc::new(handle_math)
}

fn handle_math(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    match (ctx.method, args) {
        ("float_from_bits", [Value::Int(bits)]) => Ok(Value::Float(f64::from_bits(
            u64::from_ne_bytes(bits.to_ne_bytes()),
        ))),
        (other, _) => Err(format!("unknown function `math::{other}`")),
    }
}

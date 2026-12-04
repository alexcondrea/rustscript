# Structs, Enums & Interfaces

## Structs (Defaults & Spread Updates)

Struct fields can declare default values, and existing values can be updated cleanly with `{ ...base, field: new_val }`:

```rust
pub struct Item {
    pub sku: String,
    pub price: Decimal,
    pub qty: Int = 1,
    pub note: String? = None,
}

# fn main() {
let base = Item { sku: "A1", price: 9.50d }
let updated = Item { ...base, qty: 3 }
# println("${updated.qty}")
# }
```

### Methods (`impl`)

Use `self` for read-only methods and `mut self` for mutating methods (callable only on `var` bindings):

```rust
# pub struct Item { pub sku: String, pub price: Decimal, pub qty: Int = 1 }
impl Item {
    pub fn subtotal(self) -> Decimal {
        self.price * Decimal.from_int(self.qty)
    }

    pub fn add_qty(mut self, extra: Int) {
        self.qty += extra
    }
}

# fn main() {
var draft = Item { sku: "B2", price: 4.00d }
draft.add_qty(2)
assert_eq(draft.subtotal(), 12.00d)
# }
```

---

## Enums (Algebraic Sum Types)

Enums support unit, tuple, and struct variants. When encoded to JSON via `std/json`, enums automatically serialize as flat tagged objects (`{ "type": "VariantName", ... }`):

```rust
pub enum OrderStatus {
    Pending,
    Paid { receipt_id: String },
    Failed(String),
}
```

- `OrderStatus::Pending` → `{"type":"Pending"}`
- `OrderStatus::Paid { receipt_id: "r_1" }` → `{"type":"Paid","receipt_id":"r_1"}`

---

## Interfaces (`interface` & `impl Interface for Type`)

Interfaces provide clean structural polymorphism without trait-bound soup or `Box<dyn ...>` indirection. Interfaces can be used directly as value types (`notifier: Notifier`):

```rust
use std/http::{Http, Error}
use std/json::{Json}

pub interface Notifier {
    fn notify(self, msg: String) -> Result<(), Error> !Http
}

pub struct WebhookNotifier { pub url: String }

impl Notifier for WebhookNotifier {
    fn notify(self, msg: String) -> Result<(), Error> !Http {
        let _ = Http.post_json<Map<String, String>, Json>(self.url, { "text": msg })?
        Ok(())
    }
}
```

An interface is implemented by a struct or an enum. A built-in type such as `Int` or `String` cannot implement one: wrap the value in a struct (`struct Meters { value: Int }`) and implement the interface for that. A module can still add plain methods to a built-in type with `impl Int { ... }`.

### Conditions on Arguments

A method of an interface can declare `requires` lines. They hold for every implementation: they are checked at a call through the interface type and at a call on a concrete type that implements it, at compile time for constants and when the call runs otherwise, however the method is reached. The message names the interface: `` `Shape.scale` requires `factor > 0.0`: a factor is above zero ``.

```rust
pub interface Shape {
    fn scale(self, factor: Float) -> Float
        requires factor > 0.0 else "a factor is above zero"
}

pub struct Circle { pub radius: Float }

impl Shape for Circle {
    fn scale(self, factor: Float) -> Float {
        self.radius * factor
    }
}
```

A method in `impl Shape for Circle` cannot declare a `requires` line of its own, so no implementation has a stronger or weaker precondition than the interface. See [Conditions on Arguments](control-flow-errors.md#conditions-on-arguments-requires).

### Pure Test Fakes

An `impl Interface for FakeType` is allowed to declare **fewer or zero `!Capabilities`** than the interface requires—making pure, deterministic test fakes effortless:

```rust
# use std/http::{Http, Error}
# pub interface Notifier {
#     fn notify(self, msg: String) -> Result<(), Error> !Http
# }
pub struct RecordingNotifier { pub sent: List<String> = [] }

impl Notifier for RecordingNotifier {
    fn notify(self, _msg: String) -> Result<(), Error> {
        Ok(()) // Pure! No !Http needed
    }
}
```

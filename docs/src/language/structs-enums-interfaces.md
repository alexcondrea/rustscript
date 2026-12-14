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

### What Stays in Its Module

A field or a method without `pub` is used only by the files of its own module. In another module, reading or assigning the field, naming it in a struct literal or in a spread update, and calling the method are errors: `` field `x` of `Point` is private to its module `` (help: add `pub` to the field, or use a `pub` method of `Point`) and `` method `Point.norm` is private to its module `` (help: add `pub` to the method). A struct literal outside the module that leaves out a private field without a default is `` `Point` has private fields, so it is built inside its module ``: write a `pub fn` in the module that returns the `Point`. A spread update outside the module that names only `pub` fields is fine, the private fields are copied from the base. This lets a package protect the invariants of its types. The fields of an enum variant have no privacy, and `json::decode`, `json::encode`, the decoding of SQL rows into a struct and the TypeScript types handle every field, `pub` or not. A program in a single file is one module, so everything in it is visible.

A type without `pub` cannot appear in a `pub` signature either: the parameters and the return type of a `pub fn`, a `pub` method or a method of a `pub interface`, the type of a `pub const`, the type of a `pub` field of a `pub` struct, and the payload of a variant of a `pub` enum, including inside `List<...>`, `Map<...>`, `T?`, tuples and function types. It is the error `` `leak` is `pub` but uses `Secret`, which is private to its module `` at the signature (help: add `pub` to `Secret`). A `pub` method of a private type is not reachable from outside, so it is fine.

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

An enum whose variants all carry no data (`pub enum Channel { Email, Post }`) is plain text, the variant name: `Channel::Email` → `"Email"`. One variant with data makes every variant an object, as `OrderStatus::Pending` above.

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

An interface is implemented by a struct or an enum. The methods of an `impl Shape for Circle` are as visible as `Shape` itself, so `pub` on one is an error (`` a method of `impl Shape for Circle` is as visible as `Shape` ``, help: remove `pub`). A type has one method of a name, so a method of `impl Shape for Circle` and a method of `impl Circle` cannot share a name (`` `Circle` has two methods named `area` ``, help: rename the method in `impl Circle`), and an interface is implemented once for a type (`` `Shape` is already implemented for `Circle` ``). A built-in type such as `Int` or `String` cannot implement one: wrap the value in a struct (`struct Meters { value: Int }`) and implement the interface for that. A module can still add plain methods to a built-in type with `impl Int { ... }`.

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

## Generics & Their Bounds (`Equatable`, `Ordered`)

A function or an `impl` can work for any type put in its place: `fn first<T>(items: List<T>) -> T?`. Inside the body a bare `T` can be passed around, stored and returned, and nothing else: comparing two of them has to be asked for with a bound, one bound per parameter:

```rust
fn max<T: Ordered>(a: T, b: T) -> T {
    if a > b { a } else { b }
}

fn has<T: Equatable>(items: List<T>, x: T) -> Bool {
    for item in items {
        if item == x {
            return true
        }
    }
    false
}

struct Box<T> {
    value: T,
}

impl<T: Ordered> Box {
    fn bigger(self, other: T) -> Bool {
        self.value > other
    }
}

fn main() {
    println("${max(3, 8)} ${has(["a", "b"], "b")} ${Box { value: 5 }.bigger(3)}")
}
```

- **`Equatable`** allows `==`, `!=` and the methods that find a value by equality (`contains`, `contains_key`, `group_by` keys, a map used by key). Every type holds it unless a function or an interface value sits inside, however deep; `Box<U>` holds it when `U` does.
- **`Ordered`** allows `<`, `>`, `<=` and `>=` and sorting (`sort_by_key`); it includes `Equatable`. `Int`, `Float`, `Decimal`, `String`, `DateTime`, `Date` and `Duration` are ordered, nothing else is: not a `Bool`, a list, a struct or a function.
- **A bare `T` supports neither:** `a == b` is the error "`T` may not be comparable" (help: write `<T: Equatable>`), `a < b` is "`T` may not be ordered" (help: write `<T: Ordered>`), and so is a method that compares its elements, called on a `List<T>` or a `Map<T, ...>`.
- **A call must give the parameter a type that holds the bound:** ``max(a, b)`` with two `Point`s is the error "`max` needs `T: Ordered`, and `Point` cannot be ordered" (help: compare a field instead, e.g. `max(a.x, b.x)`); `eq(double, double)` for a function `double` is "`eq` needs `T: Equatable`, and `fn(Int) -> Int` cannot be compared". The same holds where a generic function is passed or bound as a value: `apply(lt)` with `f: fn(Bool, Bool) -> Bool` is "`lt` needs `T: Ordered`, and `Bool` cannot be ordered".
- **An interface is not a bound:** `fn f<T: Named>(x: T)` is the error "a generic takes only `Equatable` or `Ordered` as a bound", and the help is the form to write: `fn f(x: Named)`. An interface is a value type already, so the parameter takes it directly. A struct or an enum takes no bound at all; the bound goes on the `impl` or the function that needs it.

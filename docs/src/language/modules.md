# Modules & `use`

A package has modules, and a module is a folder. There are no `mod.rs` files and nothing to declare: the folder a file is in decides its module.

```text
src/
  main.rsx          the root module: the entry of the package (`main`, `routes`)
  billing/
    invoice.rsx     module `billing`
    fees.rsx        module `billing` as well
    tax/
      rates.rsx     module `billing/tax`
```

## Inside a Module

The files of one folder see each other. Functions and types are written plainly, without `use` and without `pub`:

```rust
// src/billing/invoice.rsx
use std/list

# fn fee() -> Int { 1 }
pub struct Invoice {
    pub id: Int,
    pub amount: Int,
}

pub fn total(invoices: List<Invoice>) -> Int {
    let amounts = for invoice in invoices {
        invoice.amount
    }
    amounts.sum() + fee()
}
```

```rust
// src/billing/fees.rsx
fn fee() -> Int {
    1
}
```

## From Another Module

A function is called through its module, a type is imported by name:

<!-- ignore: imports the modules billing and billing/tax, which are folders of a project, not one file -->
```rust,ignore
// src/main.rsx
use billing::{Invoice}
use billing/tax

pub fn main() {
    let invoice = Invoice { id: 1, amount: 10 }
    println("${billing::total([invoice])} ${tax::rate()}")
}
```

- **`use billing`** makes `billing::` usable in this file. `use billing::{Invoice}` does the same and also imports the type `Invoice`. A module has one `use` line per file.
- **`billing::total(...)`** calls a function of the module. `::` goes into a module, `.` is a call on a value, a type or a capability. The call says where the function lives, and a local value may have the name of a module: `let user = user::find(id)?`, then `user.name`.
- **The braces hold types and capabilities:** structs, enums, interfaces, and the capabilities of a leaf or a standard module. Methods come with the type and need no import. A function is never imported by name.
- **A nested folder** is imported with its path and called by the last part: `use billing/tax`, then `tax::rate()`.
- **A function as a value** is written the same way: `amounts.sort_by_key(maths::double)`.

## Constants

A top-level `const` names a value that is known when the program is compiled. Its type is always written:

```rust
const MAX: Int = 10
const LIMIT: Int = MAX * 2 + 1
const NAMES: List<String> = ["ann", "bob"]

fn capped(n: Int, cap: Int = MAX) -> Int {
    if n > cap { cap } else { n }
}

fn main() {
    println("${capped(15)} ${LIMIT} ${NAMES}")
}
```

- **What a value may be:** a literal, a unary or binary operator on constants, another `const` (a cycle of `const`s is an error that names them), and a list, map, tuple, struct or enum literal built from constants. A call, a capability or a `let` is the error "a `const` holds a value known when the program is compiled".
- **Use:** by its bare name inside its module, as `limits::MAX` from another module after `use limits`, written like a call without the parentheses. Only a `pub const` leaves its folder; a private one is the same error a private function gets. A `const` is never imported by name.
- **It does not change:** `MAX = 2` is the error "`MAX` is a `const`". Copy it into a `var` to change the copy.
- **It is not shadowed:** `let MAX = 2` and a parameter named `MAX` (`fn f(MAX: Int)`, also in a closure) are errors whose help picks another name (`max: Int`).
- **Constant where constants are read:** a `const` counts as a constant in the conditions of `requires` (`page(ZERO)` is rejected when the program is checked) and it can be the default value of a parameter or a field.

## What Leaves a Folder

Only `pub` functions and types are visible outside their folder. Everything else stays inside the module, so two modules can each have a private `fee()` or `Row`, and a public `total()`, without meeting.

A field or a method without `pub` stays in its module as well: another module cannot read or assign the field, name it in a struct literal, or call the method. See [What Stays in Its Module](structs-enums-interfaces.md#what-stays-in-its-module).

Two functions, or two types, with one name in the same module are an error that points at both definitions. A `const` and a function share the names of functions, and the error says what the two are: "a `const` and a function are both named `N`".

## Methods that a Module Adds to a Type

A module can add methods to a built-in type (`String`, `List<T>`, `Map<K, V>`, `Int`, ...) with an `impl` of that type. The type parameters belong to the `impl`, as for a type of your own: `impl<T> List`, `impl<K, V> Map`.

```rust
impl String {
    pub fn shout(self) -> String {
        "${self}!"
    }
}

impl<T> List {
    pub fn second(self) -> T? {
        self[1]
    }
}

impl List<String> {
    pub fn shout_all(self) -> List<String> {
        for text in self {
            "${text}!"
        }
    }
}

pub fn main() {
    println("${"hi".shout()} ${[1, 2, 3].second() ?? 0} ${["a", "b"].shout_all().len()}")
}
```

- **A file has the method only if it imports the module:** any `use` line for the module counts (`use billing` or `use billing::{Invoice}`), and so does being a file of the module itself. Without the import, `"hi".shout()` is the error `type `String` has no method `shout``, and its help says `` `shout` comes from `billing`: add `use billing` ``.
- **`pub` decides what leaves the folder:** a method without `pub` is for the files of its own module.
- **The base wins:** a module cannot declare a method the base keeps (`len`, `push`, `pop` of a list, `len`, `remove` of a map, `len` of a text, ...): that is an error at the declaration.
- **Two modules, one method:** if a file imports two modules that add the same method to the same type, a call is an error that names both. There is no renaming; leave one `use` out.
- **One instantiation of a generic type:** an `impl` can name type arguments, `impl List<String>` or `impl Map<String, Int>`; a type parameter takes the places it stands for (`impl<V> Map<String, V>`). The same method can be declared for several instantiations, and a call picks the `impl` whose type matches the receiver. Two `impl`s of one module that cover a common type (`impl<T> List` and `impl List<Int>`, both with `sum`) are an error at the declaration; two imported modules clash at a call only when both match the receiver. A receiver that none matches is the error `` `sum` is a method of `List<Int>`, `List<Float>` and `List<Decimal>`, not of `List<String>` ``; a list whose element type is not known yet (`[]` without annotation) matches only an `impl` with a type parameter.
- **The receiver is `self`:** a method takes `self` first and cannot change it (no `mut self`); it returns the new value.
- **The standard modules do it this way:** `std/list`, `std/map` and `std/text` add the methods of [Lists, Maps & Texts](../standard-leafs/lists-maps-and-texts.md).

## The Root Module

The files directly in `src/` are the root module, the entry of the package: `main`, `routes` and whatever only they need. No folder can import it. Code that several modules share lives in a folder of its own:

```text
src/
  main.rsx
  shared/
    money.rsx       `use shared`, then `shared::rounded(...)`
```

A project without folders is one module: its files see each other and need no `use`.

## Packages

A package under `[dependencies]` in `rsc.toml` is called by the name it has there:

<!-- ignore: imports the package labels, which needs a project with a manifest -->
```rust,ignore
use labels                    // the code directly in the `src/` of the package
use labels/render::{Badge}    // its module `render`

pub fn main() {
    let badge: Badge = render::badge("ok")
    println("${labels::shown("ok")} ${badge}")
}
```

## Native Leafs

A native leaf is a package too. Its modules are its contract files instead of folders: `contract.rsx` is the root module, `contract/history.rsx` the module `history`.

<!-- ignore: imports the native leaf slug_leaf, which needs a project with a manifest -->
```rust,ignore
use slug_leaf::{Slug}             // the capability `Slug`, imported by name
use slug_leaf/history::{Entry}    // a type of its module `history`

pub fn url(title: String) -> String {
    "/posts/${slug_leaf::slugify(title)}"     // a plain function: pure
}

pub fn new_url(title: String) -> String !Slug {
    "/posts/${Slug.unique(title)}"            // a capability method: an effect
}
```

- **A plain function of a leaf** is called through the module, like every other function.
- **A capability of a leaf** is imported by name in every file that uses it: in a call, in a `!Slug` and in a `mock`. The top of a file then says which package an effect comes from.
- **Only a capability is mocked.** A plain function is pure, so a test calls it as it is.

## Standard Modules

A standard module is imported and called like every other module, `std/` in front:

```rust
use std/http::{Http, Request, Response, Error}    // types and the capability, by name
use std/json                                      // only its functions are used

# pub struct Degree { pub code: String }
pub fn mirror(req: Request) -> Result<Response, Error> !Http {
    let upstream = Http.get("https://api.internal${req.path}")?    // a capability method: an effect
    match json::decode<Degree>(upstream.body) {                    // a function: no effect
        Ok(degree) => Ok(http::json(degree)),
        Err(error) => Ok(http::bad_request(error.message)),
    }
}
```

- **What has no effect is a function of the module:** the response builders and parsers of `std/http` (`http::json`, `http::html`, `http::not_found`, `http::parse_query`, ...), the hashes of `std/crypto` (`crypto::sha256`, ...) and all of `std/json` (`json::encode`, `json::decode<T>`, `json::parse`).
- **What touches the outside world is a method of the capability:** `Http.get`, `Sql.query`, `Crypto.random_token`, `Fs.read_text`, and so on. The capability goes into the braces of the files that call it.
- **So a call says whether it has an effect:** `Capability.method(...)` always does, `module::function(...)` never does.
- **`std/list`, `std/map` and `std/text` add methods:** after `use std/text` a file can write `name.trim()`. They have no functions, no types and no capability.
- **A folder may be named like a standard module** (`src/http/`). A file then uses one of the two: `use http` or `use std/http`.

## Rules for Names

- **A folder name is a name.** A folder with `.rsx` files is written in code, so it is spelled like a function name (`tax_rates`, not `tax-rates`), is not a keyword, and is neither `std` nor the name of a dependency.
- **Two imported modules with the same last folder name** (`billing/tax` and `shipping/tax`) cannot be used in one file.
- **Two imported types with the same name** cannot be used in one file, and neither can an imported type with the name of a type of the module.
- **Modules may import each other,** also in a circle.

## What the Compiler Tells You

Each of these mistakes is one error, and its help shows what to write:

| Written | The help says |
| :--- | :--- |
| `total()` for a function of `billing` | add `use billing` and call it as `billing::total(...)` |
| `Invoice` for a type of `billing` | import it by name with `use billing::{Invoice}` |
| `use billing::{total}` | a function is not imported by name: `use billing` and `billing::total(...)` |
| `billing::Invoice` | a type is imported by name: write `Invoice` and `use billing::{Invoice}` |
| `billing.total()` | a module is entered with `::`: write `billing::total(...)` |
| `billing::total()` without a `use` line | add `use billing` at the top of the file |
| `billing::fee()` for a function that is not `pub` | declare it `pub fn fee` in `billing` |
| a field of a type of `billing` that is not `pub` | add `pub` to the field, or use a `pub` method of the type |
| a method of a type of `billing` that is not `pub` | add `pub` to the method |
| a struct literal of a type of `billing` that has private fields | call a `pub fn` of that module that returns the type |
| `use billing::tax` for the folder `billing/tax` | a module path is written with `/`: `use billing/tax` |
| `billing::total()` inside `billing` | write `total(...)` |
| a name of the root module, from a folder | move what is shared into a folder and import that module |
| `use payments` for a folder that does not exist | the modules the project has |
| `Slug.unique(...)` or `!Slug` without importing the capability of a leaf | import it by name: `use slug_leaf::{Slug}` |
| `mock slug_leaf { ... }` or `mock slugify { ... }` | only the methods of a capability are replaced in a test |
| `Http.json(body)`, `Crypto.sha256(text)`, `Json.encode(value)` | a function without an effect is called through its module: `http::json(body)` |
| `http::get(url)` | what touches the outside world is called on its capability: `Http.get(url)` |
| `http::json(body)` without a `use` line | add `use std/http` at the top of the file |
| `use std/http::{json}` | a function is not imported by name: `use std/http` and `http::json(...)` |
| `mock Http { json(...) => ... }` | a function of a module is called as it is |

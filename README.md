# RustScript (`.rsx`)

> **"Rust's types, `match`, and `?`, running instantly like a script with zero borrow-checker."**

**RustScript** is an opinionated, statically typed application language (`*.rsx`) and single-binary toolchain (`rsc`). It combines Rust's algebraic types and explicit error propagation with Swift's value semantics, Go's concurrency ergonomics, and Gleam's capability-isolated package model—compiled to bytecode and executed in memory in milliseconds.

---

## The 5 Core Goals

| # | Goal | What It Means in Practice |
| :- | :--- | :--- |
| **1** | **Simple & Opinionated** | One obvious way to write code. No inheritance, no trait-bound soup, no `null` vs `undefined`, no wildcard imports. |
| **2** | **Applications-First** | Value semantics + automatic memory management. Zero lifetimes (`'a`), zero borrow-checker fights, built-in `Decimal`, `DateTime`, and `<Html>`. |
| **3** | **Instant Ecosystem** | Pure community packages (zero ambient I/O) + **Capability Leafs** (`!Sql`, `!Http`) wrapping battle-tested Rust crates today and Wasm plugins tomorrow. |
| **4** | **Interpreted Feel, Static Safety** | `rsc run` lexes, parses, typechecks, and runs bytecode in memory in `<10ms`. No 45-second compile-link cycles. |
| **5** | **Human + LLM Local Reasoning** | Every mutation (`var`), early exit (`?`, `let ... else`), and side effect (`!Sql, !Http`) is visible right in the function signature and left margin. |

---

## A Short Taste (`checkout.rsx`)

```rust
use std/sql::{Sql}
use std/http::{Http, Error}
use std/list

pub struct User { pub id: Int, pub email: String }
pub struct Charge { pub id: String }

pub struct OrderItem { pub sku: String, pub price: Decimal, pub qty: Int = 1 }

pub enum OrderStatus {
    Paid { receipt_id: String },
    Declined { reason: String },
}

pub fn checkout(cart: List<OrderItem>, user_id: Int) -> Result<OrderStatus, Error> !Sql, !Http {
    let Some(user) = Sql.query_optional<User>("SELECT id, email FROM users WHERE id = ?", [user_id])? else {
        return Ok(OrderStatus::Declined { reason: "Unknown user" })
    }

    let subtotals = for item in cart {
        if item.qty <= 0 { continue }
        item.price * Decimal.from_int(item.qty)
    }

    let charge: Charge = Http.post_json("https://pay.internal/charge", {
        "email": user.email,
        "amount": "${subtotals.sum()}",
    })?

    Sql.execute("INSERT INTO receipts (user_id, tx_id) VALUES (?, ?)", [user.id, charge.id])?
    Ok(OrderStatus::Paid { receipt_id: "rcpt_${charge.id}" })
}
```

---

## Quickstart

### Install `rsc`

**Prebuilt binary (Linux & macOS):**

```bash
curl -fsSL https://raw.githubusercontent.com/alexcondrea/rustscript/main/install.sh | sh
```

**From source via Cargo (requires Rust 1.85+):**

```bash
cargo install --git https://github.com/alexcondrea/rustscript rustscript-cli
```

*(Windows & platform archives are also available on the [GitHub Releases](https://github.com/alexcondrea/rustscript/releases) page.)*

### Start a project

```bash
rsc init my-app && cd my-app
rsc run src/main.rsx     # Parse + typecheck + execute in memory (<10ms)
rsc test                 # Run inline `test "..."` blocks with deterministic Leaf mocks
rsc dev                  # Live-reload server + automatic `types.d.ts` emission for frontends
rsc doc std/sql          # Print compact, LLM-ready type & capability signatures for a Leaf
```

---

## Documentation Map

- **[The RustScript Book](https://alexcondrea.github.io/rustscript/)** — Full human & LLM documentation site ([`llms.txt`](https://alexcondrea.github.io/rustscript/llms.txt) | [`llms-full.txt`](https://alexcondrea.github.io/rustscript/llms-full.txt)).
- **[NORTH_STAR.md](./NORTH_STAR.md)** — Philosophy, language lineage, Pure Packages vs. Capability Leafs, and VM-to-Wasm architecture.
- **[SPEC.md](./SPEC.md)** — Concrete RustScript v0.3 language tour, syntax reference, and full `degrees` end-to-end example.
- **[ROADMAP.md](./ROADMAP.md)** — Completed milestones up to v0.3 (`rsc` compiler and VM, native Leafs, LLM Rosetta Stone benchmark, packages, tooling) and later work.
- **[AGENTS.md](./AGENTS.md)** — Contributor and AI-agent engineering guide for building the `rsc` Rust workspace.

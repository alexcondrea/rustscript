# Introduction

> **"Rust's types, `match`, and `?`, running instantly like a script with zero borrow-checker."**

**RustScript** (`.rsx`) is an opinionated, statically typed application language and single-binary toolchain (`rsc`). It combines Rust's algebraic data types and explicit error propagation with Swift-style Copy-on-Write value semantics, Go-style concurrency ergonomics, and Gleam-style capability isolation—compiled to bytecode and executed in memory in milliseconds.

> **Using an LLM or AI coding agent?**
> Fetch [`/llms.txt`](./llms.txt) for the compact index + 100-line Rosetta Stone, or [`/llms-full.txt`](./llms-full.txt) for this entire book as a single Markdown document.

---

## The 5 Core Goals

| # | Goal | What It Means in Practice |
| :- | :--- | :--- |
| **1** | **Simple & Opinionated** | One obvious way to write code. No inheritance, no lifetimes (`'a`), no `null` vs `undefined`, no wildcard imports. |
| **2** | **Applications-First** | Value semantics + automatic memory management. Built-in exact `Decimal`, `DateTime`, `Bytes`, and XSS-safe `<Html>`. |
| **3** | **Instant Ecosystem** | Pure `.rsx` packages (zero ambient I/O) + **Capability Leafs** (`!Sql`, `!Http`, custom Rust crates via `rsc-leaf-sdk`). |
| **4** | **Interpreted Feel, Static Safety** | `rsc run` lexes, parses, typechecks, and executes bytecode in memory in `<10ms`—and `rsc build` bundles into a single native binary. |
| **5** | **Human + LLM Local Reasoning** | Every mutation (`var`), early exit (`?`, `let ... else`), and side effect (`!Sql, !Http`) is visible right in the function signature. |

---

## A Short Taste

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

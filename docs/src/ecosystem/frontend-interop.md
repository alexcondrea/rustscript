# Frontend Interop & TypeScript Definitions

RustScript is designed to pair effortlessly with any frontend—either server-rendered `<Html>` views or a TypeScript SPA (React, Vue, Svelte, Solid).

## Automatic `.d.ts` Generation (`rsc types` & `rsc dev`)

Every `pub struct` and `pub enum` in your `.rsx` codebase maps cleanly to TypeScript interfaces and discriminated unions:

```bash
# One-off emission
rsc types src/main.rsx -o web/src/api.d.ts

# Continuous sync during development
rsc dev --static web/dist --dts ./web/src/api.d.ts
```

For example, this RustScript model:

```rust
pub struct OrderItem { pub sku: String, pub price: Decimal, pub qty: Int = 1 }

pub enum OrderStatus {
    Pending,
    Paid { receipt_id: String },
}
```

Emits:

```ts
export interface OrderItem {
  sku: string;
  price: string;
  qty: number;
}

export type OrderStatus =
  | { type: "Pending" }
  | { type: "Paid"; receipt_id: string };
```

## Serving Static Assets

The handler serves the built frontend from its last arm, after the API routes. `Http.static_file(dir, req)` answers a file of the folder by the request path, and `index.html` for `/` and for a path without an extension, so the router of the SPA gets its own routes; it reads a file, so the handler says `!Http`:

```rust
use std/http::{Http, Method, Request, Response, Error}

pub fn main() -> Result<(), Error> !Http {
    Http.serve(routes)
}

pub fn routes(req: Request) -> Result<Response, Error> !Http {
    match (req.method, req.segments) {
        (Method::Get, ["api", "health"]) => Ok(http::text("ok")),
        _ => Ok(Http.static_file("web/dist", req) ?? http::not_found()),
    }
}
```

`rsc build --static web/dist` bundles the folder into the executable, where `Http.static_file("web/dist", req)` reads the bundled copy: name the folder as it was given to `--static`.

# Frontend Interop & TypeScript Definitions

RustScript is designed to pair effortlessly with any frontend—either server-rendered `<Html>` views or a TypeScript SPA (React, Vue, Svelte, Solid).

## Automatic `.d.ts` Generation (`rsc types` & `rsc dev`)

Every `pub struct` and `pub enum` in your `.rsx` codebase maps cleanly to TypeScript interfaces and discriminated unions:

```bash
# One-off emission
rsc types src/main.rsx -o web/src/api.d.ts

# Continuous sync during development
rsc dev --port 3000 --static ./web/dist --dts ./web/src/api.d.ts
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

Use `--static ./web/dist` with `rsc dev` or call `Http.static_file("./web/dist", req)` directly in your route handler for SPA fallback routing; it reads from disk, so the handler says `!Http`.

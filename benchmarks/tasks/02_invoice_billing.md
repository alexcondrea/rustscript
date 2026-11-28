# Benchmark Task 02: Exact Decimal Invoice Billing (`Decimal` + `enum` + CoW `mut self` + `!Clock, !Log`)

Write a single self-contained RustScript module with:
1. `pub struct LineItem { pub sku: String, pub unit_price: Decimal, pub qty: Int = 1 }` with `impl LineItem`:
   - `pub fn line_total(self) -> Decimal`
2. `pub enum Discount { NoneYet, Percent { pct: Int }, Fixed { amount: Decimal } }`
3. `pub struct Invoice { pub id: String, pub items: List<LineItem>, pub discount: Discount, pub issued_at: DateTime }` with `impl Invoice`:
   - `pub fn add_item(mut self, item: LineItem)`
   - `pub fn subtotal(self) -> Decimal` (sums `line_total()` for positive-qty items)
   - `pub fn total(self) -> Decimal` (applies `Discount`; never drops below `0.00d`)
4. `pub enum PaymentOutcome { Paid { invoice_id: String, charged: Decimal, at: DateTime }, ZeroBalance { invoice_id: String } }`
5. `pub fn finalize_invoice(inv: Invoice) -> PaymentOutcome !Clock, Log` using `Clock.now()` and logging via `Log.info("invoice_finalized", {"id": inv.id})`.
6. Inline `test "..."` blocks testing:
   - Exact `Decimal` precision (`0.10d + 0.20d == 0.30d` style line items), `Percent` and `Fixed` discounts, and floor at `0.00d`.
   - Copy-on-Write value semantics (`var draft = original; draft.add_item(...)` leaves `original.items.len()` unchanged).
   - Flat discriminated union `Json.encode` output on `PaymentOutcome` inside `mock Clock` + `mock Log`.

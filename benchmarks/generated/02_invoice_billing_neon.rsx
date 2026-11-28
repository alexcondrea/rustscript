use std/json::{Json}
use std/clock::{Clock}
use std/log::{Log}

pub struct LineItem {
    pub sku: String,
    pub unit_price: Decimal,
    pub qty: Int = 1,
}

impl LineItem {
    pub fn line_total(self) -> Decimal {
        self.unit_price * Decimal.from_int(self.qty)
    }
}

pub enum Discount {
    NoneYet,
    Percent { pct: Int },
    Fixed { amount: Decimal },
}

pub struct Invoice {
    pub id: String,
    pub items: List<LineItem>,
    pub discount: Discount,
    pub issued_at: DateTime,
}

impl Invoice {
    pub fn add_item(mut self, item: LineItem) {
        self.items.push(item)
    }

    pub fn subtotal(self) -> Decimal {
        var sum = 0.00d
        for item in self.items {
            if item.qty > 0 {
                sum = sum + item.line_total()
            }
        }
        sum
    }

    pub fn total(self) -> Decimal {
        let sub = self.subtotal()
        let discounted = match self.discount {
            Discount::NoneYet => sub,
            Discount::Percent { pct } => sub - (sub * Decimal.from_int(pct) / 100d),
            Discount::Fixed { amount } => sub - amount,
        }
        if discounted < 0.00d { 0.00d } else { discounted }
    }
}

pub enum PaymentOutcome {
    Paid { invoice_id: String, charged: Decimal, at: DateTime },
    ZeroBalance { invoice_id: String },
}

pub fn finalize_invoice(inv: Invoice) -> PaymentOutcome !Clock, Log {
    let charged = inv.total()
    Log.info("invoice_finalized", {"id": inv.id})
    if charged > 0.00d {
        PaymentOutcome::Paid { invoice_id: inv.id, charged: charged, at: Clock.now() }
    } else {
        PaymentOutcome::ZeroBalance { invoice_id: inv.id }
    }
}

test "exact Decimal precision, discounts, and 0.00d floor" {
    let now = DateTime.from_unix(1764331200)
    let inv = Invoice {
        id: "INV-PREC",
        items: [
            LineItem { sku: "PEN", unit_price: 0.10d },
            LineItem { sku: "PAD", unit_price: 0.20d, qty: 1 },
            LineItem { sku: "VOID", unit_price: 99.00d, qty: 0 },
        ],
        discount: Discount::NoneYet,
        issued_at: now,
    }
    assert_eq(inv.subtotal(), 0.30d)
    assert_eq(inv.total(), 0.30d)

    let pct_inv = Invoice {
        id: "INV-PCT",
        items: [LineItem { sku: "SVC", unit_price: 10.00d, qty: 2 }],
        discount: Discount::Percent { pct: 15 },
        issued_at: now,
    }
    assert_eq(pct_inv.subtotal(), 20.00d)
    assert_eq(pct_inv.total(), 17.00d)

    let over_pct = Invoice { ...pct_inv, discount: Discount::Percent { pct: 120 } }
    assert_eq(over_pct.total(), 0.00d)

    let fixed_inv = Invoice { ...pct_inv, discount: Discount::Fixed { amount: 7.50d } }
    assert_eq(fixed_inv.total(), 12.50d)

    let over_fixed = Invoice { ...pct_inv, discount: Discount::Fixed { amount: 25.00d } }
    assert_eq(over_fixed.total(), 0.00d)
}

test "Copy-on-Write value semantics for Invoice.add_item" {
    let original = Invoice {
        id: "INV-COW",
        items: [LineItem { sku: "A1", unit_price: 5.00d }],
        discount: Discount::NoneYet,
        issued_at: DateTime.from_unix(1764331200),
    }
    var draft = original
    draft.add_item(LineItem { sku: "B2", unit_price: 2.50d, qty: 2 })

    assert_eq(original.items.len(), 1)
    assert_eq(original.total(), 5.00d)
    assert_eq(draft.items.len(), 2)
    assert_eq(draft.total(), 10.00d)
}

test "finalize_invoice and flat discriminated union Json.encode with mock Clock and Log" {
    let ts = DateTime.from_unix(1764331200)
    mock Clock {
        now() => ts
    } in {
        mock Log {
            info(msg, fields) => {
                assert_eq(msg, "invoice_finalized")
                assert_eq(fields.contains_key("id"), true)
            }
        } in {
            let paid_inv = Invoice {
                id: "INV-1",
                items: [
                    LineItem { sku: "X1", unit_price: 0.10d },
                    LineItem { sku: "X2", unit_price: 0.20d },
                ],
                discount: Discount::NoneYet,
                issued_at: ts,
            }
            let paid_outcome = finalize_invoice(paid_inv)
            assert_eq(
                paid_outcome,
                PaymentOutcome::Paid { invoice_id: "INV-1", charged: 0.30d, at: ts },
            )

            let encoded_paid = Json.encode(paid_outcome)
            match Json.decode<PaymentOutcome>(encoded_paid) {
                Ok(PaymentOutcome::Paid { invoice_id, charged, at }) => {
                    assert_eq(invoice_id, "INV-1")
                    assert_eq(charged, 0.30d)
                    assert_eq(at, ts)
                }
                _ => assert_eq(true, false),
            }

            let zero_inv = Invoice {
                id: "INV-2",
                items: [LineItem { sku: "Z1", unit_price: 5.00d }],
                discount: Discount::Fixed { amount: 10.00d },
                issued_at: ts,
            }
            let zero_outcome = finalize_invoice(zero_inv)
            assert_eq(zero_outcome, PaymentOutcome::ZeroBalance { invoice_id: "INV-2" })

            let encoded_zero = Json.encode(zero_outcome)
            match Json.decode<Map<String, String>>(encoded_zero) {
                Ok(fields) => {
                    assert_eq(fields["type"], Some("ZeroBalance"))
                    assert_eq(fields["invoice_id"], Some("INV-2"))
                }
                Err(_) => assert_eq(true, false),
            }
        }
    }
}

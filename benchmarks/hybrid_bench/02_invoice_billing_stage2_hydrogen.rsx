use std/clock::{Clock}
use std/log::{Log}
use std/json::{Json}

pub struct LineItem { pub sku: String, pub unit_price: Decimal, pub qty: Int = 1 }

impl LineItem {
    pub fn line_total(self) -> Decimal {
        self.unit_price * Decimal.from_int(self.qty)
    }
}

pub enum Discount { NoneYet, Percent { pct: Int }, Fixed { amount: Decimal } }

pub struct Invoice { pub id: String, pub items: List<LineItem>, pub discount: Discount, pub issued_at: DateTime }

impl Invoice {
    pub fn add_item(mut self, item: LineItem) {
        self.items.push(item)
    }
    
    pub fn subtotal(self) -> Decimal {
        self.items.filter(fn(i) { i.qty > 0 }).map(fn(i) { i.line_total() }).sum()
    }
    
    pub fn total(self) -> Decimal {
        var result = self.subtotal()
        result = match self.discount {
            Discount::NoneYet => result,
            Discount::Percent { pct } => result * (Decimal.from_int(100 - pct) / 100d),
            Discount::Fixed { amount } => result - amount
        }
        if result < 0d {
            0d
        } else {
            result
        }
    }
}

pub enum PaymentOutcome { Paid { invoice_id: String, charged: Decimal, at: DateTime }, ZeroBalance { invoice_id: String } }

pub fn finalize_invoice(inv: Invoice) -> PaymentOutcome !Clock, Log {
    let total = inv.total()
    let outcome = if total == 0d {
        PaymentOutcome::ZeroBalance { invoice_id: inv.id }
    } else {
        PaymentOutcome::Paid { invoice_id: inv.id, charged: total, at: Clock.now() }
    }
    
    Log.info("invoice_finalized", {"id": inv.id})
    outcome
}

test "Exact Decimal Invoice Billing" {
    let original = Invoice {
        id: "INV001",
        items: [LineItem { sku: "A1", unit_price: 0.10d, qty: 2 }],
        discount: Discount::Percent { pct: 10 },
        issued_at: DateTime.parse("2026-11-28T12:00:00Z")?,
    };
    
    var draft = original;
    draft.add_item(LineItem { sku: "A2", unit_price: 0.20d, qty: 3 });
    
    assert_eq(original.items.len(), 1)
    assert_eq(draft.items.len(), 2)
    
    assert_eq(draft.subtotal(), 0.80d) // (0.10 * 2) + (0.20 * 3) = 0.20 + 0.60 = 0.80d
    assert_eq(draft.total(), 0.72d) // 0.80 * 0.90 = 0.72d
    
    mock Clock {
        now() => DateTime.parse("2026-11-28T12:00:00Z")?,
        unix_ms() => 1746820800000,
        sleep_ms(_ms) => ()
    } in {
        mock Log {
            info(_msg, _fields) => ()
        } in {
            let outcome = finalize_invoice(draft)
            assert_eq(outcome, PaymentOutcome::Paid { invoice_id: "INV001", charged: 0.72d, at: Clock.now() })
        }
    }
}

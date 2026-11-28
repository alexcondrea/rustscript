use std/clock::{Clock}
use std/log::{Log}
use std/json::Json

pub struct LineItem { pub sku: String, pub unit_price: Decimal, pub qty: Int = 1 }

impl LineItem {
    pub fn line_total(self) -> Decimal {
        self.unit_price * Decimal.from_int(self.qty)
    }
}

pub enum Discount { NoneYet, Percent { pct: Int }, Fixed { amount: Decimal } }

pub struct Invoice { pub id: String, pub items: List<LineItem>, pub discount: Discount, pub issued_at: DateTime }

impl Invoice {
    pub fn add_item(mut self, item: LineItem) -> Self {
        self.items.push(item)
        self
    }
    
    pub fn subtotal(self) -> Decimal {
        self.items.iter().filter(|i| i.qty > 0).map(|i| i.line_total()).sum()
    }
    
    pub fn total(self) -> Decimal {
        let mut result = self.subtotal()
        match &self.discount {
            Discount::NoneYet => result,
            Discount::Percent { pct } => result * (Decimal.from_int(100 - pct) / 100d),
            Discount::Fixed { amount } => result - amount
        }
        if result < Decimal.from_int(0) {
            Decimal.from_int(0)
        } else {
            result
        }
    }
}

pub enum PaymentOutcome { Paid { invoice_id: String, charged: Decimal, at: DateTime }, ZeroBalance { invoice_id: String } }

pub fn finalize_invoice(inv: Invoice) -> PaymentOutcome !Clock, Log {
    let outcome = match inv.total() {
        Decimal.from_int(0) => PaymentOutcome::ZeroBalance { invoice_id: inv.id },
        _ => PaymentOutcome::Paid { invoice_id: inv.id, charged: inv.total(), at: Clock.now() }
    };
    
    Log.info("invoice_finalized", {"id": inv.id})
    outcome
}

test "Exact Decimal Invoice Billing" {
    let original = Invoice {
        id: "INV001".into(),
        items: List::new().push(LineItem { sku: "A1".into(), unit_price: 0.10d, qty: 2 }),
        discount: Discount::Percent { pct: 10 },
        issued_at: DateTime.parse("2026-11-28T12:00:00Z").unwrap(),
    };
    
    var draft = original;
    draft.add_item(LineItem { sku: "A2".into(), unit_price: 0.20d, qty: 3 });
    
    assert_eq(draft.subtotal(), Decimal.from_int(1.50d))
    assert_eq(draft.total(), Decimal.from_int(1.35d)) // 1.50 * (1 - 10%) = 1.35
    
    let outcome = finalize_invoice(draft)
    assert_eq(outcome, PaymentOutcome::Paid { invoice_id: "INV001".into(), charged: Decimal.from_int(1.35d), at: Clock.now() })
    
    mock Clock {
        now() => Clock.now(),
        unix_ms() => 1746820800000,
        sleep_ms(_) => ()
    } in {
        assert_eq(outcome.at.unix_ms(), 1746820800000)
    }
    
    mock Log {
        info(msg, fields = {}) => (),
        _ => ()
    } in {}
}

// expect: #7 open, #8 paid, 7, circle 3, Named(#7)
use billing::{Invoice, Status, Named}
use shapes::{Shape}

fn label(named: Named) -> String {
    "Named(${named.name()})"
}

pub fn main() -> String {
    let first = Invoice.open(7)
    var second = Invoice.open(8)
    second.pay()
    let Invoice { id, .. } = first
    let shape = match shapes::unit() {
        Shape::Circle(radius) => "circle ${radius}",
        Shape::Square { side } => "square ${side}",
    }
    "${first.describe()}, ${second.describe()}, ${id}, ${shape}, ${label(first)}"
}

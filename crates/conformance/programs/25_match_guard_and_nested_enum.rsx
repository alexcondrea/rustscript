// expect: big
pub enum Shape { Circle(Int), Square { side: Int } }
pub fn main() -> String {
    let shape = Shape::Square { side: 9 }
    match shape {
        Shape::Circle(r) => "circle ${r}",
        Shape::Square { side } if side > 5 => "big",
        Shape::Square { side } => "small ${side}",
    }
}

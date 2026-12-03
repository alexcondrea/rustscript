// expect: big
pub enum Shape { Circle(Int), Square { side: Int } }
pub fn main() {
    let shape = Shape::Square { side: 9 }
    let text = match shape {
        Shape::Circle(r) => "circle ${r}",
        Shape::Square { side } if side > 5 => "big",
        Shape::Square { side } => "small ${side}",
    }
    println(text)
}

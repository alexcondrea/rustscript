pub enum Shape {
    Circle(Int),
    Square { side: Int },
}

pub fn unit() -> Shape {
    Shape::Circle(3)
}

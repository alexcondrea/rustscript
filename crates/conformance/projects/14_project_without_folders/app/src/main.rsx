// expect: Point { x: 1, y: 2 } 3
pub fn main() -> String {
    let point = Point { x: 1, y: 2 }
    "${point} ${sum(point)}"
}

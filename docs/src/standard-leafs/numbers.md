# Numbers (`std/math`)

`Int`, `Float` and `Decimal` have their arithmetic, `abs`, `min`, `max` and rounding
without an import. `use std/math` adds constants and the functions of analysis
and trigonometry. None of it touches the outside world, so nothing here needs a `mock`.

## Constants

| Constant | Value |
| :--- | :--- |
| `math::PI`, `math::E` | π and Euler's number |
| `math::MAX_INT`, `math::MIN_INT` | the greatest and the smallest `Int` |
| `math::MAX_FLOAT` | the greatest finite `Float`, about 1.8 × 10³⁰⁸ |
| `math::SMALLEST_FLOAT` | the smallest `Float` above zero, about 4.9 × 10⁻³²⁴ |
| `math::EPSILON` | the gap between `1.0` and the next `Float` above it |
| `math::INFINITY`, `math::NAN` | the infinity (`-math::INFINITY` is the negative one) and the value that is not a number |

## Methods of `Float`

| Method | What it gives |
| :--- | :--- |
| `x.sqrt()`, `x.cbrt()` | the square root, the cube root |
| `x.pow(y)` | `x` to the power `y`, both `Float` |
| `x.exp()`, `x.exp_m1()` | e to the power `x`, and that minus 1, exact also for an `x` close to zero |
| `x.log(base = math::E)` | the logarithm; `x.log()` is the natural one, `x.log(10.0)` and `x.log(2.0)` are exact on the powers of their base |
| `x.log_1p()` | `(1.0 + x).log()`, exact also for an `x` close to zero |
| `x.sin()`, `x.cos()`, `x.tan()` | the trigonometric functions of an angle in radians |
| `x.asin()`, `x.acos()`, `x.atan()` | their inverses, in radians |
| `y.atan2(x)` | the angle of the point (`x`, `y`), from `-math::PI` to `math::PI` |
| `x.sinh()`, `x.cosh()`, `x.tanh()`, `x.asinh()`, `x.acosh()`, `x.atanh()` | the hyperbolic functions and their inverses |
| `x.hypot(y)` | the length of the diagonal, `(x * x + y * y).sqrt()` without overflow on the way |
| `x.is_nan()`, `x.is_infinite()`, `x.is_finite()` | what kind of value `x` is |
| `x.to_bits()` | the 64 bits of `x` (IEEE 754) as an `Int`; `math::float_from_bits(n)` reads them back |

- **Results follow IEEE 754.** An argument outside a function's domain gives `NaN` (`(-1.0).sqrt()`), a result too large gives an infinity, and neither stops the program; ask with `is_nan()` and `is_finite()`.
- **The rest is in the base language.** The remainder of a division is `x % y`; the next whole number up, down and the nearest are `x.ceil()`, `x.floor()` and `x.round()` (an `Int`); the whole part is `Int.from_float(x)`.

```rust
use std/math

fn distance(x: Float, y: Float) -> Float {
    x.hypot(y)
}

fn main() {
    let area = math::PI * 2.0.pow(2.0)
    println("${area.to_fixed(2)} ${distance(3.0, 4.0)} ${1000.0.log(10.0)}")
}
```

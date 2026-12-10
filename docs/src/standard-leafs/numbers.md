# Numbers & Randomness (`std/math`, `std/random`)

`Int`, `Float` and `Decimal` have their arithmetic, `abs`, `min`, `max` and rounding
without an import. `use std/math` adds constants, the functions of analysis
and trigonometry, and the bits of an `Int`; none of it touches the outside world.
`std/random` draws random numbers, an effect, through the capability `Random`.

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

## Bits of `Int`

RustScript has no bit operators: `&`, `|`, `^`, `<<` and `>>` are not in the language, and these
methods are the one way. They work on the 64-bit two's complement pattern of the number (`-1` has
all 64 bits set) and never overflow, unlike `+` and `*`, which stop the program when the result
does not fit.

| Method | What it gives |
| :--- | :--- |
| `a.bit_and(b)`, `a.bit_or(b)`, `a.bit_xor(b)`, `a.bit_not()` | and, or, exclusive or, every bit flipped |
| `a.shift_left(n)` | the bits moved `n` places to the left, zeros coming in; `n` of 64 or more gives `0` |
| `a.shift_right(n, unsigned = false)` | the bits moved `n` places to the right; the sign bit comes in, or zeros with `unsigned` set to `true` |
| `a.rotate_left(n)` | the bits rotated, those that leave on the left coming back on the right; a negative `n` rotates to the right |
| `a.count_ones()`, `a.leading_zeros()`, `a.trailing_zeros()` | how many bits are set, how many zeros lead or trail |
| `a.bit_length()` | how many bits the number needs: `0` for `0`, `64` for a negative number |
| `a.reverse_bits()`, `a.reverse_bytes()` | the bits, or the 8 bytes, in reverse order |

- **A shift count is zero or more.** A negative one is a compile error when it is written in the source and stops the program otherwise; `rotate_left` takes either direction.

```rust
use std/math

fn has_flag(flags: Int, flag: Int) -> Bool {
    flags.bit_and(flag) != 0
}

fn main() {
    let read = 1
    let write = 1.shift_left(1)
    let flags = read.bit_or(write)
    println("${has_flag(flags, write)} ${flags.count_ones()} ${flags.to_base(2)}")
}
```

## Randomness: `Random`

Random numbers come from outside the program, so they are methods of the capability `Random`, and a
function that draws one says `!Random`. Every number comes from the operating system's
cryptographically secure generator (ChaCha, seeded from the operating system): the same source serves a dice roll, a sample and a secret.

| Method | What it gives |
| :--- | :--- |
| `Random.int(start, end)` | a whole number from `start` up to, but not including, `end`, as the range `start..end` counts; `end` must be greater than `start` |
| `Random.float()` | a float from `0.0` up to, but not including, `1.0` |
| `Random.choice(items)` | one element of a list, each as likely, as an optional: `None` for an empty list |
| `Random.shuffle(items)` | the elements of a list in a random order, every order as likely |

- **Random bytes and tokens** come from `Crypto.random_token(bytes)` in `std/crypto`, as hex text; `Bytes.from_hex` turns it into `Bytes`.
- **There is no seed.** A test fixes what `Random` gives with `mock`, as for every capability.

```rust
use std/random::{Random}

fn roll() -> Int !Random {
    Random.int(1, 7)
}

fn pick(names: List<String>) -> String? !Random {
    Random.choice(names)
}

test "a mocked roll" {
    let rolled = mock Random {
        int(start, _end) => start,
    } in {
        roll()
    }
    assert_eq(rolled, 1)
}
```

# Numbers & Randomness (`std/math`, `std/random`)

`Int`, `Float` and `Decimal` have their arithmetic, `abs`, `min`, `max` and rounding
without an import, and so does a `BigInt` its arithmetic, `min`, `max` and `compare`, and an `Int` has the bit operators `&`, `|`, `^`, `<<`, `>>`, `!` and
wrapping arithmetic. `use std/math` adds constants, the functions of analysis
and trigonometry, and more on the bits of an `Int`; none of it touches the outside world.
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

The bits of an `Int` are its 64-bit two's complement pattern (`-1` has all 64 bits set). The
base language works on them with operators, spelled and bound as in Rust; they never overflow:

| Operator | What it gives |
| :--- | :--- |
| `a & b`, `a \| b`, `a ^ b` | the bits set in both, in at least one, in exactly one (`^` is not a power: that is `x.pow(y)`) |
| `!a` | every bit flipped (`!` on a `Bool` stays the logical not) |
| `a << n` | the bits moved `n` places to the left, zeros coming in; `n` of 64 or more gives `0` |
| `a >> n` | the bits moved `n` places to the right, the sign bit coming in; `n` of 64 or more gives `0` or `-1` |
| `x &= b`, `x \|= b`, `x ^= b`, `x <<= n`, `x >>= n` | the same, assigned back to a `var` |

`* / %` bind tighter than `+ -`, then come `<< >>`, `&`, `^`, `|`, and the comparisons after them:
`flags & mask != 0` is `(flags & mask) != 0`, `1 + 2 << 3` is `24`.

- **A shift count is zero or more.** A negative one is a compile error when it is written in the source and stops the program otherwise.
- **Wrapping arithmetic.** `+`, `-` and `*` stop the program when the result does not fit; a hash or a checksum that wants the result on the 64 bits writes `a.wrapping_add(b)`, `a.wrapping_sub(b)`, `a.wrapping_mul(b)`, without an import.

`use std/math` adds what has no operator:

| Method | What it gives |
| :--- | :--- |
| `a.shift_right_unsigned(n)` | `a >> n` with zeros coming in instead of the sign bit, the 64 bits read without a sign; `n` of 64 or more gives `0`, a negative `n` is an error as for `>>` |
| `a.rotate_left(n)` | the bits rotated, those that leave on the left coming back on the right; a negative `n` rotates to the right |
| `a.count_ones()`, `a.leading_zeros()`, `a.trailing_zeros()` | how many bits are set, how many zeros lead or trail |
| `a.bit_length()` | how many bits the number needs: `0` for `0`, `64` for a negative number |
| `a.reverse_bits()`, `a.reverse_bytes()` | the bits, or the 8 bytes, in reverse order |

```rust
use std/math

const READ: Int = 1 << 0
const WRITE: Int = 1 << 1

fn has_flag(flags: Int, flag: Int) -> Bool {
    flags & flag != 0
}

fn fnv_1a(text: String) -> Int {
    let data = Bytes.from_utf8(text)
    var hash = -3750763034362895579
    for i in 0..data.len() {
        hash ^= data.read_uint(i, 1) ?? 0
        hash = hash.wrapping_mul(1099511628211)
    }
    hash
}

fn main() {
    let flags = READ | WRITE
    println("${has_flag(flags, WRITE)} ${flags.count_ones()} ${flags.to_base(2)} ${fnv_1a("hello")}")
}
```

## Whole numbers of any size: `BigInt`

A `BigInt` is a whole number without a limit on its size, for what does not fit into the 64
bits of an `Int`: big factorials and powers, keys and identifiers of 128 bits or more, exact
counting. It is a value type of its own; an `Int` stays 64 bits with checked overflow.

| Written | What it gives |
| :--- | :--- |
| `BigInt.parse(text, base = 10)` | a `BigInt?`, `None` unless the text is an optional `-` and digits of the base (2 to 36), as for `Int.parse` |
| `BigInt.from_int(n)` | the `Int` as a `BigInt`, exactly; the one way, since `b + 1` does not mix the types |
| `a + b`, `a - b`, `a * b` | exact, never an overflow |
| `a / b`, `a % b` | cut toward zero as for an `Int` (`-7 / 2` is `-3`, `-7 % 2` is `-1`); by zero a runtime error |
| `a == b`, `a < b`, `a.compare(b)`, `a.min(b)`, `a.max(b)` | order by value; a `BigInt` meets `T: Ordered` |
| `"${b}"` | the decimal digits; JSON writes them as a string |
| `b.pow(exponent)` (`use std/math`) | `b` to the power, an exponent of 0 or more; a result of more than 67108864 bits stops the program |
| `b.to_base(base)` (`use std/math`) | the digits in a base from 2 to 36, letters in lower case |
| `b.to_int()` (`use std/math`) | an `Int?`, `None` when the number does not fit into 64 bits |

```rust
use std/math

fn factorial(n: Int) -> BigInt {
    var product = BigInt.from_int(1)
    for i in 1..n + 1 {
        product = product * BigInt.from_int(i)
    }
    product
}

fn main() {
    let big = factorial(30)
    let key = BigInt.parse("ffffffffffffffffffffffffffffffff", 16) ?? BigInt.from_int(0)
    println("${big} ${big.to_int()} ${key + BigInt.from_int(1)} ${BigInt.from_int(2).pow(64).to_base(16)}")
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
| `Random.bytes(count)` | `count` random bytes (0 up to 1 GiB), for a key, a nonce or a secret |

- **A token as text** is `Crypto.random_token(bytes)` in `std/crypto`, hex; `Random.bytes` gives the bytes themselves.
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

pub const PI: Float = 3.141592653589793
pub const E: Float = 2.718281828459045
pub const MAX_INT: Int = 9223372036854775807
pub const MIN_INT: Int = -9223372036854775807 - 1
// The greatest finite `Float`, about 1.8 times 10 to the 308th.
pub const MAX_FLOAT: Float = 179769313486231570814527423731704356798070567525844996598917476803157260780028538760589558632766878171540458953514382464234321326889464182768467546703537516986049910576551282076245490090389328944075868508455133942304583236903222948165808559332123348274797826204144723168738177180919299881250404026184124858368.0
// The smallest `Float` above zero, about 4.9 times 10 to the -324th.
pub const SMALLEST_FLOAT: Float = 0.000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000005
// The gap between 1.0 and the next `Float` above it.
pub const EPSILON: Float = 0.0000000000000002220446049250313
pub const INFINITY: Float = 1.0 / 0.0
pub const NAN: Float = 0.0 / 0.0

impl Float {
    pub fn acos(self) -> Float
    pub fn acosh(self) -> Float
    pub fn asin(self) -> Float
    pub fn asinh(self) -> Float
    pub fn atan(self) -> Float
    // The angle of the point (`x`, `self`) from the positive x axis, in
    // radians from -PI to PI.
    pub fn atan2(self, x: Float) -> Float
    pub fn atanh(self) -> Float
    pub fn cbrt(self) -> Float
    pub fn cos(self) -> Float
    pub fn cosh(self) -> Float
    pub fn exp(self) -> Float
    // `self.exp() - 1.0`, exact also when `self` is close to zero.
    pub fn exp_m1(self) -> Float
    pub fn hypot(self, other: Float) -> Float
    pub fn is_finite(self) -> Bool
    pub fn is_infinite(self) -> Bool
    pub fn is_nan(self) -> Bool
    pub fn log(self, base: Float = 2.718281828459045) -> Float
    // `(1.0 + self).log()`, exact also when `self` is close to zero.
    pub fn log_1p(self) -> Float
    pub fn pow(self, exponent: Float) -> Float
    pub fn sin(self) -> Float
    pub fn sinh(self) -> Float
    pub fn sqrt(self) -> Float
    pub fn tan(self) -> Float
    pub fn tanh(self) -> Float
    pub fn to_bits(self) -> Int
}

// The bits of an `Int` are its 64-bit two's complement pattern: `-1` has
// all 64 bits set. `& | ^ << >>` and `!` are operators of the language.
impl Int {
    // How many bits the number needs: 0 for 0, 64 for a negative number.
    pub fn bit_length(self) -> Int
    pub fn count_ones(self) -> Int
    pub fn leading_zeros(self) -> Int
    pub fn reverse_bits(self) -> Int
    pub fn reverse_bytes(self) -> Int
    // A negative count rotates to the right.
    pub fn rotate_left(self, count: Int) -> Int
    // `self >> count` with zeros coming in from the left instead of the
    // sign bit, the 64 bits read without a sign; 64 or more gives 0.
    pub fn shift_right_unsigned(self, count: Int) -> Int
        requires count >= 0 else "a shift moves the bits by zero places or more; `rotate_left` takes a negative count"
    pub fn trailing_zeros(self) -> Int
}

// A whole number of any size; `BigInt.parse` and `BigInt.from_int` make
// one, and `+ - * / %`, `==` and `<` work on two of them as on `Int`.
impl BigInt {
    // `self` raised to `exponent`; a result of more than 67108864 bits
    // stops the program.
    pub fn pow(self, exponent: Int) -> BigInt
        requires exponent >= 0 else "the exponent of `pow` is zero or more; a negative power of a whole number is a fraction"
    // The digits in a base from 2 to 36, letters in lower case and a `-` in
    // front of a negative number.
    pub fn to_base(self, base: Int) -> String
        requires base >= 2 && base <= 36 else "16 is hexadecimal, 8 octal and 2 binary"
    // `None` when the number does not fit into the 64 bits of an `Int`.
    pub fn to_int(self) -> Int?
}

pub fn float_from_bits(bits: Int) -> Float

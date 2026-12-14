//! Desugared Intermediate Representation (IR) for RustScript (`rsc-ir`).
//!
//! Lowers the type-checked AST and all surface syntax sugar (`{ ...spread }`, struct/fn defaults,
//! `?.` optional chaining, `??` nullish coalescing, `let ... else`, `${}` interpolation,
//! and `for` list comprehensions) into explicit, backend-agnostic IR ready for the
//! Register Bytecode VM today and WebAssembly tomorrow.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;

use rsc_diagnostics::JSON_FUNCTIONS;
pub use rsc_parser::ast::UnaryOp as IrUnaryOp;
use rsc_parser::ast::{self, BinOp, Receiver};
pub use rsc_typeck::{FieldInfo, Ty, TypeEnv, VariantInfo};

pub type FuncId = usize;

/// Whether `text` is an optional `-`, at least one ASCII digit and,
/// optionally, a `.` with at least one ASCII digit after it: the one form
/// `Int.parse`, `Float.parse` and `Decimal.parse` read (`Int.parse` without
/// the fraction).
pub fn is_plain_number(text: &str) -> bool {
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    digits(whole) && fraction.is_none_or(digits)
}

/// Exact base-10 fixed-point `Decimal` (`mantissa * 10^-scale`).
#[derive(Debug, Clone, Copy)]
pub struct Decimal {
    pub mantissa: i128,
    pub scale: u8,
}

impl Decimal {
    pub fn from_int(n: i64) -> Self {
        Self {
            mantissa: n as i128,
            scale: 0,
        }
    }

    /// What `Decimal.parse(text)` accepts: an optional `-`, digits, and
    /// optionally a `.` followed by digits. No sign `+`, no `d` suffix, no
    /// spaces, no missing side of the dot.
    pub fn parse_text(text: &str) -> Option<Self> {
        let fraction_digits = text
            .split_once('.')
            .map_or(0, |(_, fraction)| fraction.len());
        if !is_plain_number(text) || fraction_digits > Self::MAX_PARSED_SCALE {
            return None;
        }
        Self::parse(text)
    }

    /// The most fractional digits `parse_text` reads: more do not fit the
    /// 128-bit mantissa.
    const MAX_PARSED_SCALE: usize = 38;

    /// Reads a literal or a stored value; more lenient than `parse_text`.
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim().strip_suffix('d').unwrap_or(raw.trim());
        if s.is_empty() {
            return None;
        }
        let (neg, rest) = if let Some(r) = s.strip_prefix('-') {
            (true, r)
        } else if let Some(r) = s.strip_prefix('+') {
            (false, r)
        } else {
            (false, s)
        };

        let (int_part, frac_part) = match rest.split_once('.') {
            Some((a, b)) => (a, b),
            None => (rest, ""),
        };
        if int_part.is_empty() && frac_part.is_empty() {
            return None;
        }
        if !int_part.bytes().all(|b| b.is_ascii_digit())
            || !frac_part.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        let scale = u8::try_from(frac_part.len()).ok()?;
        let combined = format!("{int_part}{frac_part}");
        let mut mantissa = combined.parse::<i128>().ok()?;
        if neg {
            mantissa = -mantissa;
        }
        Some(Self { mantissa, scale })
    }

    /// The most fractional digits `round` produces.
    pub const MAX_ROUND_PLACES: u8 = 18;

    /// Rounded half away from zero to exactly `places` fractional digits:
    /// the result has that scale even when the digits are zeros. `None`
    /// when it does not fit.
    pub fn round(self, places: u8) -> Option<Self> {
        if places >= self.scale {
            let factor = 10i128.checked_pow(u32::from(places - self.scale))?;
            return Some(Self {
                mantissa: self.mantissa.checked_mul(factor)?,
                scale: places,
            });
        }
        // A divisor beyond i128 is larger than twice any mantissa: zero.
        let Some(divisor) = 10i128.checked_pow(u32::from(self.scale - places)) else {
            return Some(Self {
                mantissa: 0,
                scale: places,
            });
        };
        let quotient = self.mantissa / divisor;
        let remainder = self.mantissa % divisor;
        let away_from_zero = if remainder.unsigned_abs() * 2 >= divisor.unsigned_abs() {
            self.mantissa.signum()
        } else {
            0
        };
        Some(Self {
            mantissa: quotient + away_from_zero,
            scale: places,
        })
    }

    /// The whole part, the fraction cut off (toward zero). `None` when it
    /// does not fit into an `i64`.
    pub fn trunc_to_int(self) -> Option<i64> {
        let whole = match 10i128.checked_pow(u32::from(self.scale)) {
            Some(divisor) => self.mantissa / divisor,
            None => 0,
        };
        i64::try_from(whole).ok()
    }

    /// The next whole number down. `None` when it does not fit into an `i64`.
    pub fn floor_to_int(self) -> Option<i64> {
        let whole = match 10i128.checked_pow(u32::from(self.scale)) {
            Some(divisor) => self.mantissa.div_euclid(divisor),
            None => i128::from(self.mantissa < 0).wrapping_neg(),
        };
        i64::try_from(whole).ok()
    }

    /// The next whole number up. `None` when it does not fit into an `i64`.
    pub fn ceil_to_int(self) -> Option<i64> {
        let whole = match 10i128.checked_pow(u32::from(self.scale)) {
            Some(divisor) => {
                let down = self.mantissa.div_euclid(divisor);
                if self.mantissa.rem_euclid(divisor) > 0 {
                    down + 1
                } else {
                    down
                }
            }
            None => i128::from(self.mantissa > 0),
        };
        i64::try_from(whole).ok()
    }

    /// The `f64` nearest to the decimal value.
    pub fn to_float(self) -> f64 {
        format!("{}e-{}", self.mantissa, self.scale)
            .parse()
            .unwrap_or(f64::NAN)
    }

    /// `mantissa * 10^digits`, `None` when it does not fit.
    fn scaled_up(mantissa: i128, digits: u8) -> Option<i128> {
        mantissa.checked_mul(10i128.checked_pow(u32::from(digits))?)
    }

    /// Both mantissas at the larger of the two scales. `None` when the one
    /// with fewer fractional digits does not fit at that scale.
    fn align(self, other: Self) -> Option<(i128, i128, u8)> {
        Some(if self.scale < other.scale {
            (
                Self::scaled_up(self.mantissa, other.scale - self.scale)?,
                other.mantissa,
                other.scale,
            )
        } else {
            (
                self.mantissa,
                Self::scaled_up(other.mantissa, self.scale - other.scale)?,
                self.scale,
            )
        })
    }

    pub fn checked_neg(self) -> Option<Self> {
        Some(Self {
            mantissa: self.mantissa.checked_neg()?,
            scale: self.scale,
        })
    }

    pub fn checked_add(self, rhs: Self) -> Option<Self> {
        let (a, b, scale) = self.align(rhs)?;
        Some(Self {
            mantissa: a.checked_add(b)?,
            scale,
        })
    }

    pub fn checked_sub(self, rhs: Self) -> Option<Self> {
        let (a, b, scale) = self.align(rhs)?;
        Some(Self {
            mantissa: a.checked_sub(b)?,
            scale,
        })
    }

    pub fn checked_mul(self, rhs: Self) -> Option<Self> {
        let mut m = self.mantissa.checked_mul(rhs.mantissa)?;
        let mut s = u16::from(self.scale) + u16::from(rhs.scale);
        while s > 8 && m % 10 == 0 {
            m /= 10;
            s -= 1;
        }
        Some(Self {
            mantissa: m,
            scale: u8::try_from(s).ok()?,
        })
    }

    /// The remainder of the division, exact, with the sign of `self`. `None`
    /// for a division by zero and for operands that cannot be aligned to one
    /// scale without leaving the 128-bit digits.
    pub fn checked_rem(self, rhs: Self) -> Option<Self> {
        if rhs.mantissa == 0 {
            return None;
        }
        let (a, b, scale) = self.align(rhs)?;
        Some(Self {
            mantissa: a.wrapping_rem(b),
            scale,
        })
    }

    /// `None` for a division by zero and for a result that does not fit;
    /// `is_zero` tells the two apart.
    pub fn checked_div(self, rhs: Self) -> Option<Self> {
        if rhs.mantissa == 0 {
            return None;
        }
        let target_extra: u8 = 6;
        let (a, b, _) = self.align(rhs)?;
        let scaled_num = Self::scaled_up(a, target_extra)?;
        let mut m = scaled_num.checked_div(b)?;
        let mut s = target_extra;
        let min_scale = self.scale.max(rhs.scale);
        while s > min_scale && m % 10 == 0 {
            m /= 10;
            s -= 1;
        }
        Some(Self {
            mantissa: m,
            scale: s,
        })
    }

    pub fn normalized_parts(self) -> (i128, u8) {
        if self.mantissa == 0 {
            return (0, 0);
        }
        let mut m = self.mantissa;
        let mut s = self.scale;
        while s > 0 && m % 10 == 0 {
            m /= 10;
            s -= 1;
        }
        (m, s)
    }
}

impl PartialEq for Decimal {
    fn eq(&self, other: &Self) -> bool {
        self.normalized_parts() == other.normalized_parts()
    }
}
impl Eq for Decimal {}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Decimal {
    fn cmp(&self, other: &Self) -> Ordering {
        if let Some((a, b, _)) = self.align(*other) {
            return a.cmp(&b);
        }
        // The one with fewer fractional digits does not fit at the scale of
        // the other, so it is not zero and its magnitude is the larger one:
        // its sign decides.
        if self.scale < other.scale {
            self.mantissa.cmp(&0)
        } else {
            0.cmp(&other.mantissa)
        }
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.scale == 0 {
            return write!(f, "{}", self.mantissa);
        }
        let scale = usize::from(self.scale);
        let sign = if self.mantissa < 0 { "-" } else { "" };
        // At least one digit before the point: `0.05` has the digits `005`.
        let digits = format!(
            "{:0>width$}",
            self.mantissa.unsigned_abs(),
            width = scale + 1
        );
        let (int_part, frac_part) = digits.split_at(digits.len() - scale);
        write!(f, "{sign}{int_part}.{frac_part}")
    }
}

/// The attributes of an element that hold a URL.
pub fn is_url_attribute(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "href" | "src" | "action" | "formaction" | "poster" | "cite" | "srcset" | "xlink:href"
    )
}

#[derive(Debug, Clone)]
pub struct IrFieldDef {
    pub name: String,
    pub ty: Ty,
    /// The function without parameters that computes the default, in the
    /// module that declares the struct: a decoder fills a missing field with it.
    pub default_fn: Option<FuncId>,
}

#[derive(Debug, Clone)]
pub struct IrStructDef {
    pub name: String,
    pub fields: Vec<IrFieldDef>,
}

#[derive(Debug, Clone)]
pub struct IrEnumDef {
    pub name: String,
    pub variants: HashMap<String, rsc_typeck::VariantInfo>,
    /// The names of the variants in the order they are declared.
    pub variant_order: Vec<String>,
    /// The functions that compute the defaults of the fields of struct
    /// variants, by variant and field.
    pub default_fns: HashMap<(String, String), FuncId>,
}

/// SQL and JSON hold an enum whose variants carry no data as the name of
/// its variant, written as it is declared.
impl IrEnumDef {
    /// The first variant, in declaration order, that carries data.
    pub fn variant_with_data(&self) -> Option<&str> {
        self.variant_order
            .iter()
            .find(|variant| {
                !matches!(
                    self.variants.get(*variant),
                    Some(rsc_typeck::VariantInfo::Unit)
                )
            })
            .map(String::as_str)
    }

    pub fn is_unit_only(&self) -> bool {
        self.variant_with_data().is_none()
    }

    /// The variant named exactly `text`, when no variant carries data.
    pub fn unit_variant(&self, text: &str) -> Option<&str> {
        if !self.is_unit_only() {
            return None;
        }
        self.variant_order
            .iter()
            .find(|variant| *variant == text)
            .map(String::as_str)
    }

    /// The error for `shown`, which names no variant: `` column `status`: `actv` is not a `Status` (Active, Archived) ``.
    pub fn not_a_variant(&self, place: Option<&str>, shown: &str) -> String {
        let place = place.map(|place| format!("{place}: ")).unwrap_or_default();
        format!(
            "{place}`{shown}` is not a `{}` ({})",
            rsc_diagnostics::display_name(&self.name),
            self.variant_order.join(", ")
        )
    }
}

#[derive(Debug, Clone)]
pub struct IrFunction {
    pub id: FuncId,
    pub name: String,
    pub params: Vec<String>,
    pub captures: Vec<String>,
    pub mutates_self: bool,
    pub body: IrExpr,
}

#[derive(Debug, Clone)]
pub struct IrTest {
    pub name: String,
    pub func_id: FuncId,
}

#[derive(Debug, Clone)]
pub struct IrProgram {
    pub structs: HashMap<String, IrStructDef>,
    pub enums: HashMap<String, IrEnumDef>,
    pub functions: Vec<IrFunction>,
    pub fn_by_name: HashMap<String, FuncId>,
    pub tests: Vec<IrTest>,
    pub entry_fn: Option<FuncId>,
    /// Where each statement that `rsc test --cover` counts stands: the
    /// index is the point an `IrExpr::Cover` marks. Empty unless the program
    /// was lowered with `lower_module_covering`.
    pub cover_points: Vec<rsc_diagnostics::Span>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IrBinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    And,
    Or,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

impl IrBinOp {
    fn of(op: BinOp) -> Option<IrBinOp> {
        Some(match op {
            BinOp::Add => IrBinOp::Add,
            BinOp::Sub => IrBinOp::Sub,
            BinOp::Mul => IrBinOp::Mul,
            BinOp::Div => IrBinOp::Div,
            BinOp::Rem => IrBinOp::Rem,
            BinOp::Eq => IrBinOp::Eq,
            BinOp::NotEq => IrBinOp::NotEq,
            BinOp::Lt => IrBinOp::Lt,
            BinOp::LtEq => IrBinOp::LtEq,
            BinOp::Gt => IrBinOp::Gt,
            BinOp::GtEq => IrBinOp::GtEq,
            BinOp::And => IrBinOp::And,
            BinOp::Or => IrBinOp::Or,
            BinOp::BitAnd => IrBinOp::BitAnd,
            BinOp::BitOr => IrBinOp::BitOr,
            BinOp::BitXor => IrBinOp::BitXor,
            BinOp::Shl => IrBinOp::Shl,
            BinOp::Shr => IrBinOp::Shr,
            BinOp::NullCoalesce => return None,
        })
    }

    /// Whether the operation can stop the program, so that it carries the
    /// place in the source for the error.
    fn can_fail(self) -> bool {
        matches!(
            self,
            IrBinOp::Add
                | IrBinOp::Sub
                | IrBinOp::Mul
                | IrBinOp::Div
                | IrBinOp::Rem
                | IrBinOp::Lt
                | IrBinOp::LtEq
                | IrBinOp::Gt
                | IrBinOp::GtEq
                | IrBinOp::Shl
                | IrBinOp::Shr
        )
    }
}

/// `lhs op rhs`, located at `span` when it can fail.
fn binary_at(op: IrBinOp, lhs: IrExpr, rhs: IrExpr, span: rsc_diagnostics::Span) -> IrExpr {
    let binary = IrExpr::Binary {
        op,
        lhs: Box::new(lhs),
        rhs: Box::new(rhs),
    };
    if op.can_fail() {
        IrExpr::Located {
            span,
            expr: Box::new(binary),
        }
    } else {
        binary
    }
}

#[derive(Debug, Clone)]
pub enum IrEnumPayload {
    Unit,
    Tuple(Vec<IrExpr>),
    Struct(Vec<(String, IrExpr)>),
}

#[derive(Debug, Clone)]
pub enum IrHtmlChild {
    Text(String),
    Expr(IrExpr),
}

#[derive(Debug, Clone)]
pub enum IrLValue {
    Var(String),
    Field {
        base: Box<IrLValue>,
        field: String,
    },
    Index {
        base: Box<IrLValue>,
        index: Box<IrExpr>,
    },
}

#[derive(Debug, Clone)]
pub enum IrStmt {
    Let { name: String, value: IrExpr },
    Assign { target: IrLValue, value: IrExpr },
    Expr(IrExpr),
}

#[derive(Debug, Clone)]
pub enum IrPattern {
    Wildcard,
    Bind(String),
    Bool(bool),
    Int(i64),
    String(String),
    Tuple(Vec<IrPattern>),
    List {
        elements: Vec<IrPattern>,
        has_rest: bool,
    },
    OptionSome(Box<IrPattern>),
    OptionNone,
    ResultOk(Box<IrPattern>),
    ResultErr(Box<IrPattern>),
    Enum {
        enum_name: Option<String>,
        variant: String,
        payload: IrEnumPatternPayload,
    },
}

#[derive(Debug, Clone)]
pub enum IrEnumPatternPayload {
    Unit,
    Tuple(Vec<IrPattern>),
    Struct(Vec<(String, IrPattern)>),
}

#[derive(Debug, Clone)]
pub struct IrMatchArm {
    pub pattern: IrPattern,
    pub guard: Option<IrExpr>,
    pub body: IrExpr,
}

#[derive(Debug, Clone)]
pub enum IrExpr {
    Unit,
    Bool(bool),
    Int(i64),
    Float(f64),
    Decimal(Decimal),
    String(String),
    Var(String),
    MakeTuple(Vec<IrExpr>),
    MakeList(Vec<IrExpr>),
    MakeMap(Vec<(IrExpr, IrExpr)>),
    MakeStruct {
        name: String,
        fields: Vec<(String, IrExpr)>,
    },
    MakeEnum {
        enum_name: String,
        variant: String,
        payload: IrEnumPayload,
    },
    MakeOption(Option<Box<IrExpr>>),
    MakeResult {
        is_ok: bool,
        val: Box<IrExpr>,
    },
    MakeHtml {
        tag: String,
        /// The name, the value, and whether the value is a URL that comes
        /// from the program and is checked for its scheme when it is built.
        attrs: Vec<(String, IrExpr, bool)>,
        children: Vec<IrHtmlChild>,
    },
    MakeClosure {
        func_id: FuncId,
        captures: Vec<String>,
    },
    Unary {
        op: IrUnaryOp,
        expr: Box<IrExpr>,
    },
    Binary {
        op: IrBinOp,
        lhs: Box<IrExpr>,
        rhs: Box<IrExpr>,
    },
    /// `expr`, standing where `span` is written in the source: a run-time
    /// error of the instructions it becomes names that place.
    Located {
        span: rsc_diagnostics::Span,
        expr: Box<IrExpr>,
    },
    /// The `Int`s from `start` up to, not including, `end`, as a list. A
    /// backend may run a `ForLoop` over a `Range` without building that list.
    Range {
        start: Box<IrExpr>,
        end: Box<IrExpr>,
    },
    Concat(Vec<IrExpr>),
    GetField {
        base: Box<IrExpr>,
        field: String,
    },
    Index {
        base: Box<IrExpr>,
        index: Box<IrExpr>,
    },
    /// The element an assignment or a `mut self` call changes, on the way to
    /// the place: the element itself, and a run-time error when it is missing.
    IndexExisting {
        base: Box<IrExpr>,
        index: Box<IrExpr>,
    },
    CallFn {
        func_id: FuncId,
        args: Vec<IrExpr>,
    },
    CallValue {
        callee: Box<IrExpr>,
        args: Vec<IrExpr>,
    },
    CallBuiltin {
        group: String,
        method: String,
        type_arg: Option<Ty>,
        args: Vec<IrExpr>,
        writeback: Option<IrLValue>,
    },
    CallMethod {
        method_func_id: FuncId,
        mutates_self: bool,
        receiver: Box<IrExpr>,
        writeback: Option<IrLValue>,
        args: Vec<IrExpr>,
    },
    /// Dynamic dispatch when static receiver type wasn't directly named (e.g., inside generic/inferred chain)
    CallMethodByName {
        method: String,
        type_arg: Option<Ty>,
        receiver: Box<IrExpr>,
        writeback: Option<IrLValue>,
        args: Vec<IrExpr>,
    },
    CallCapability {
        cap: String,
        method: String,
        /// The type argument the leaf decodes into: the type parameter that
        /// the return type of the method names (`R` of `post_json<T, R>`).
        type_arg: Option<Ty>,
        /// The return type of a generic method with the type arguments of
        /// this call: what a `mock` arm must answer with.
        ret_ty: Option<Ty>,
        args: Vec<IrExpr>,
    },
    Seq(Vec<IrStmt>, Box<IrExpr>),
    If {
        cond: Box<IrExpr>,
        then_br: Box<IrExpr>,
        else_br: Box<IrExpr>,
    },
    ForLoop {
        iter: Box<IrExpr>,
        binding: IrPattern,
        body: Box<IrExpr>,
        collect_list: bool,
    },
    Match {
        scrutinee: Box<IrExpr>,
        arms: Vec<IrMatchArm>,
    },
    Mock {
        capability: String,
        handlers: Vec<(String, IrExpr)>,
        /// Variables of the enclosing function that a handler changes. The
        /// handlers and the enclosing function share them, so a change made
        /// while a handler runs is seen outside and by the next call.
        shared: Vec<String>,
        body: Box<IrExpr>,
    },
    Try {
        expr: Box<IrExpr>,
        in_test: bool,
    },
    Return(Box<IrExpr>),
    Break,
    Continue,
    /// Statement `cover_points[point]` is about to run: a unit value that
    /// only a program lowered for coverage contains.
    Cover(usize),
}

pub fn lower_module(module: &ast::Module, env: &TypeEnv) -> IrProgram {
    lower_module_covering(module, env, &HashSet::new())
}

/// `lower_module`, with an `IrExpr::Cover` before every statement, block
/// tail and match arm of the files in `files`, outside `test` blocks.
pub fn lower_module_covering(
    module: &ast::Module,
    env: &TypeEnv,
    files: &HashSet<u32>,
) -> IrProgram {
    let mut lowerer = Lowerer {
        cover_files: files,
        cover_points: Vec::new(),
        env,
        structs: HashMap::new(),
        enums: HashMap::new(),
        functions: Vec::new(),
        fn_by_name: HashMap::new(),
        const_names: BTreeSet::new(),
        method_ids: HashMap::new(),
        tests: Vec::new(),
        local_scopes: vec![BTreeSet::new()],
        in_test: false,
        tmp_counter: 0,
    };
    lowerer.run(module)
}

struct Lowerer<'a> {
    env: &'a TypeEnv,
    cover_files: &'a HashSet<u32>,
    cover_points: Vec<rsc_diagnostics::Span>,
    structs: HashMap<String, IrStructDef>,
    enums: HashMap<String, IrEnumDef>,
    functions: Vec<IrFunction>,
    fn_by_name: HashMap<String, FuncId>,
    /// The `const`s: each is a function without parameters whose body is
    /// its value, called where the name is used.
    const_names: BTreeSet<String>,
    method_ids: HashMap<(String, String), (FuncId, bool)>,
    tests: Vec<IrTest>,
    local_scopes: Vec<BTreeSet<String>>,
    in_test: bool,
    tmp_counter: usize,
}

impl<'a> Lowerer<'a> {
    /// The marker of a new coverage point at `span`, when the program is
    /// lowered for coverage and `span` is in a covered file outside a test.
    fn cover_at(&mut self, span: rsc_diagnostics::Span) -> Option<IrStmt> {
        if self.in_test || !self.cover_files.contains(&span.file_id) {
            return None;
        }
        self.cover_points.push(span);
        Some(IrStmt::Expr(IrExpr::Cover(self.cover_points.len() - 1)))
    }

    /// `expr`, counted as one statement at `span` for coverage.
    fn covered(&mut self, span: rsc_diagnostics::Span, expr: IrExpr) -> IrExpr {
        match self.cover_at(span) {
            Some(mark) => IrExpr::Seq(vec![mark], Box::new(expr)),
            None => expr,
        }
    }

    fn fresh_tmp(&mut self, prefix: &str) -> String {
        let id = self.tmp_counter;
        self.tmp_counter += 1;
        format!("${prefix}_{id}")
    }

    fn push_scope(&mut self) {
        self.local_scopes.push(BTreeSet::new());
    }

    fn pop_scope(&mut self) {
        self.local_scopes.pop();
    }

    fn declare_local(&mut self, name: &str) {
        if let Some(s) = self.local_scopes.last_mut() {
            s.insert(name.to_string());
        }
    }

    fn all_visible_locals(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        for s in &self.local_scopes {
            out.extend(s.iter().cloned());
        }
        out
    }

    fn is_local(&self, name: &str) -> bool {
        self.local_scopes.iter().rev().any(|s| s.contains(name))
    }

    fn reserve_func(&mut self, name: String) -> FuncId {
        let id = self.functions.len();
        self.functions.push(IrFunction {
            id,
            name,
            params: Vec::new(),
            captures: Vec::new(),
            mutates_self: false,
            body: IrExpr::Unit,
        });
        id
    }

    fn run(&mut self, module: &ast::Module) -> IrProgram {
        // Pre-allocate FuncIds so mutually recursive functions & methods resolve directly
        for item in &module.items {
            match item {
                ast::Item::Fn(f) => {
                    let id = self.reserve_func(f.sig.name.clone());
                    self.fn_by_name.insert(f.sig.name.clone(), id);
                }
                ast::Item::Const(c) => {
                    let id = self.reserve_func(c.name.clone());
                    self.fn_by_name.insert(c.name.clone(), id);
                    self.const_names.insert(c.name.clone());
                }
                ast::Item::Impl(imp) => {
                    let owner = self.impl_owner(imp);
                    for m in &imp.methods {
                        let fq = format!("{}::{}", owner, m.sig.name);
                        let id = self.reserve_func(fq.clone());
                        let mutates = m.sig.receiver == Receiver::MutSelf;
                        self.method_ids
                            .insert((owner.clone(), m.sig.name.clone()), (id, mutates));
                        self.fn_by_name.insert(fq, id);
                    }
                }
                _ => {}
            }
        }

        let env = self.env;
        for (name, s_info) in &env.structs {
            let fields = s_info
                .fields
                .iter()
                .map(|f| IrFieldDef {
                    name: f.name.clone(),
                    ty: f.ty.clone(),
                    default_fn: f
                        .default_expr
                        .as_ref()
                        .map(|e| self.default_function(&format!("{name}.{}", f.name), e)),
                })
                .collect();
            self.structs.insert(
                name.clone(),
                IrStructDef {
                    name: name.clone(),
                    fields,
                },
            );
        }

        for (name, e_info) in &env.enums {
            let mut default_fns = HashMap::new();
            for (variant, info) in &e_info.variants {
                let rsc_typeck::VariantInfo::Struct(fields) = info else {
                    continue;
                };
                for field in fields {
                    if let Some(expr) = &field.default_expr {
                        let id = self
                            .default_function(&format!("{name}::{variant}.{}", field.name), expr);
                        default_fns.insert((variant.clone(), field.name.clone()), id);
                    }
                }
            }
            self.enums.insert(
                name.clone(),
                IrEnumDef {
                    name: name.clone(),
                    variants: e_info.variants.clone().into_iter().collect(),
                    variant_order: e_info.variant_order.clone(),
                    default_fns,
                },
            );
        }

        // Lower function, method, and test bodies
        for item in &module.items {
            match item {
                ast::Item::Fn(f) => {
                    let id = self.fn_by_name[&f.sig.name];
                    self.in_test = false;
                    self.push_scope();
                    let mut params = Vec::new();
                    for p in &f.sig.params {
                        params.push(p.name.clone());
                        self.declare_local(&p.name);
                    }
                    let body = self.lower_block(&f.body);
                    let body = self.guard_with_requirements(&f.sig, body);
                    self.pop_scope();
                    self.functions[id].params = params;
                    self.functions[id].body = body;
                }
                ast::Item::Impl(imp) => {
                    let owner = self.impl_owner(imp);
                    for m in &imp.methods {
                        let (id, mutates) = self.method_ids[&(owner.clone(), m.sig.name.clone())];
                        self.in_test = false;
                        self.push_scope();
                        let mut params = Vec::new();
                        if m.sig.receiver != Receiver::None {
                            params.push("self".to_string());
                            self.declare_local("self");
                        }
                        for p in &m.sig.params {
                            params.push(p.name.clone());
                            self.declare_local(&p.name);
                        }
                        let body = self.lower_block(&m.body);
                        let body = self.guard_method_with_requirements(&owner, &m.sig, body);
                        self.pop_scope();
                        self.functions[id].params = params;
                        self.functions[id].mutates_self = mutates;
                        self.functions[id].body = body;
                    }
                }
                ast::Item::Const(c) => {
                    let id = self.fn_by_name[&c.name];
                    self.in_test = false;
                    self.push_scope();
                    let body = self.lower_expr(&c.value);
                    self.pop_scope();
                    self.functions[id].body = body;
                }
                ast::Item::Test(t) => {
                    let id = self.reserve_func(format!("test::{}", t.name));
                    self.in_test = true;
                    self.push_scope();
                    let body = self.lower_block(&t.body);
                    self.pop_scope();
                    self.in_test = false;
                    self.functions[id].body = body;
                    self.tests.push(IrTest {
                        name: t.name.clone(),
                        func_id: id,
                    });
                }
                _ => {}
            }
        }

        let entry_fn = self.fn_by_name.get("main").copied();

        IrProgram {
            structs: std::mem::take(&mut self.structs),
            enums: std::mem::take(&mut self.enums),
            functions: std::mem::take(&mut self.functions),
            fn_by_name: std::mem::take(&mut self.fn_by_name),
            tests: std::mem::take(&mut self.tests),
            entry_fn,
            cover_points: std::mem::take(&mut self.cover_points),
        }
    }

    /// What a failed `requires` line of `function` does when the call runs.
    fn requirement_failure(function: &str, requirement: &ast::Requirement) -> IrExpr {
        IrExpr::Located {
            span: requirement.span,
            expr: Box::new(IrExpr::CallBuiltin {
                group: "Core".into(),
                method: "requires_failed".into(),
                type_arg: None,
                args: vec![IrExpr::String(format!(
                    "`{}` requires `{}`: {}",
                    rsc_diagnostics::display_name(function),
                    requirement.text,
                    requirement.message
                ))],
                writeback: None,
            }),
        }
    }

    /// `body` behind the `requires` lines of its function, the first line
    /// checked first. The parameters are in scope.
    fn guard_with_requirements(&mut self, sig: &ast::FnSig, body: IrExpr) -> IrExpr {
        let mut guarded = body;
        for requirement in sig.requires.iter().rev() {
            let condition = self.lower_expr(&requirement.condition);
            guarded = IrExpr::If {
                cond: Box::new(condition),
                then_br: Box::new(guarded),
                else_br: Box::new(Self::requirement_failure(&sig.name, requirement)),
            };
        }
        guarded
    }

    /// `body` of a method behind its conditions. A method that implements an
    /// interface method has those of the interface, written with the names
    /// the interface gives the parameters, so these are bound to the
    /// parameters of the method first.
    fn guard_method_with_requirements(
        &mut self,
        owner: &str,
        sig: &ast::FnSig,
        body: IrExpr,
    ) -> IrExpr {
        let Some(info) = self
            .env
            .methods
            .get(&(owner.to_string(), sig.name.clone()))
            .filter(|info| info.params.len() == sig.params.len())
        else {
            return self.guard_with_requirements(sig, body);
        };
        let renamed: Vec<IrStmt> = sig
            .params
            .iter()
            .zip(&info.requires_names)
            .filter(|(param, name)| &param.name != *name)
            .map(|(param, name)| IrStmt::Let {
                name: name.clone(),
                value: IrExpr::Var(param.name.clone()),
            })
            .collect();
        let requires = info.requires.clone();
        let name = info.name.clone();
        self.push_scope();
        for stmt in &renamed {
            if let IrStmt::Let { name, .. } = stmt {
                self.declare_local(name);
            }
        }
        let mut guarded = body;
        for requirement in requires.iter().rev() {
            let condition = self.lower_expr(&requirement.condition);
            guarded = IrExpr::If {
                cond: Box::new(condition),
                then_br: Box::new(guarded),
                else_br: Box::new(Self::requirement_failure(&name, requirement)),
            };
        }
        self.pop_scope();
        if renamed.is_empty() {
            guarded
        } else {
            IrExpr::Seq(renamed, Box::new(guarded))
        }
    }

    /// The call of a capability method behind the `requires` lines of its
    /// declaration, checked before the call reaches whatever answers it: the
    /// leaf, or an arm of a `mock`. The arguments are evaluated once, in
    /// order, and bound to the names of the parameters the conditions read.
    fn capability_call(
        &mut self,
        cap: &str,
        method: &str,
        type_arg: Option<Ty>,
        ret_ty: Option<Ty>,
        info: Option<&rsc_typeck::FnInfo>,
        args: Vec<IrExpr>,
    ) -> IrExpr {
        let Some(info) = info.filter(|info| !info.requires.is_empty()) else {
            return IrExpr::CallCapability {
                cap: cap.to_string(),
                method: method.to_string(),
                type_arg,
                ret_ty,
                args,
            };
        };
        let mut evaluated = Vec::new();
        let mut bound = Vec::new();
        let mut call_args = Vec::new();
        for (name, value) in info.requires_names.iter().zip(args) {
            let tmp = self.fresh_tmp("arg");
            evaluated.push(IrStmt::Let {
                name: tmp.clone(),
                value,
            });
            bound.push(IrStmt::Let {
                name: name.clone(),
                value: IrExpr::Var(tmp.clone()),
            });
            call_args.push(IrExpr::Var(tmp));
        }
        let mut guarded = IrExpr::CallCapability {
            cap: cap.to_string(),
            method: method.to_string(),
            type_arg,
            ret_ty,
            args: call_args,
        };
        // The conditions are written where the method is declared: only the
        // parameters are in scope, never a local of the caller.
        let caller_scopes = std::mem::replace(&mut self.local_scopes, vec![BTreeSet::new()]);
        for name in &info.requires_names {
            self.declare_local(name);
        }
        for requirement in info.requires.iter().rev() {
            let condition = self.lower_expr(&requirement.condition);
            guarded = IrExpr::If {
                cond: Box::new(condition),
                then_br: Box::new(guarded),
                else_br: Box::new(Self::requirement_failure(&info.name, requirement)),
            };
        }
        self.local_scopes = caller_scopes;
        IrExpr::Seq(evaluated, Box::new(IrExpr::Seq(bound, Box::new(guarded))))
    }

    /// The call of a method the VM provides, behind the `requires` lines the
    /// contract declares for it. The receiver and the arguments are evaluated
    /// once, in order, and then bound to the names of the parameters, which
    /// the conditions read.
    fn native_method_call(
        &mut self,
        receiver: IrExpr,
        method: &str,
        type_arg: Option<Ty>,
        writeback: Option<IrLValue>,
        args: &[ast::CallArg],
        span: rsc_diagnostics::Span,
    ) -> IrExpr {
        let guarded = self.env.guarded_native_calls.get(&span).and_then(|call| {
            self.env
                .extensions
                .get(&(call.type_name.clone(), method.to_string()))
                .and_then(|all| all.iter().find(|known| known.owner == call.owner))
                .map(|known| known.info.clone())
        });
        let Some(info) = guarded else {
            let ir_args = match self.env.method_defaults.get(&span).cloned() {
                Some(params) => self.fill_default_args(&params, args),
                None => args.iter().map(|a| self.lower_expr(&a.value)).collect(),
            };
            return IrExpr::CallMethodByName {
                method: method.to_string(),
                type_arg,
                receiver: Box::new(receiver),
                writeback,
                args: ir_args,
            };
        };
        let ordered = self.fill_default_args(&info.params, args);
        let receiver_tmp = self.fresh_tmp("recv");
        let mut evaluated = vec![IrStmt::Let {
            name: receiver_tmp.clone(),
            value: receiver,
        }];
        let mut bound = vec![IrStmt::Let {
            name: "self".to_string(),
            value: IrExpr::Var(receiver_tmp.clone()),
        }];
        let mut call_args = Vec::new();
        for (param, value) in info.params.iter().zip(ordered) {
            let tmp = self.fresh_tmp("arg");
            evaluated.push(IrStmt::Let {
                name: tmp.clone(),
                value,
            });
            bound.push(IrStmt::Let {
                name: param.name.clone(),
                value: IrExpr::Var(tmp.clone()),
            });
            call_args.push(IrExpr::Var(tmp));
        }
        let mut guarded_call = IrExpr::CallMethodByName {
            method: method.to_string(),
            type_arg,
            receiver: Box::new(IrExpr::Var(receiver_tmp)),
            writeback,
            args: call_args,
        };
        let caller_scopes = std::mem::replace(&mut self.local_scopes, vec![BTreeSet::new()]);
        self.declare_local("self");
        for param in &info.params {
            self.declare_local(&param.name);
        }
        for requirement in info.requires.iter().rev() {
            let condition = self.lower_expr(&requirement.condition);
            guarded_call = IrExpr::If {
                cond: Box::new(condition),
                then_br: Box::new(guarded_call),
                else_br: Box::new(Self::requirement_failure(&info.name, requirement)),
            };
        }
        self.local_scopes = caller_scopes;
        IrExpr::Seq(
            evaluated,
            Box::new(IrExpr::Seq(bound, Box::new(guarded_call))),
        )
    }

    fn lower_block(&mut self, block: &ast::Block) -> IrExpr {
        if block.stmts.is_empty() {
            return match &block.tail {
                Some(t) => {
                    let tail = self.lower_expr(t);
                    self.covered(t.span(), tail)
                }
                None => IrExpr::Unit,
            };
        }

        self.push_scope();
        let mut ir_stmts = Vec::new();

        for stmt in &block.stmts {
            let span = match stmt {
                ast::Stmt::Let { span, .. }
                | ast::Stmt::Var { span, .. }
                | ast::Stmt::Assign { span, .. } => *span,
                ast::Stmt::Expr(e) => e.span(),
            };
            ir_stmts.extend(self.cover_at(span));
            match stmt {
                ast::Stmt::Let {
                    pattern,
                    value,
                    else_block,
                    ..
                } => {
                    let val_ir = self.lower_expr(value);
                    if let ast::Pattern::Ident(name, _) = pattern
                        && else_block.is_none()
                    {
                        self.declare_local(name);
                        ir_stmts.push(IrStmt::Let {
                            name: name.clone(),
                            value: val_ir,
                        });
                        continue;
                    }

                    // Destructuring or `let ... else`: match into extracted bindings!
                    let pat_ir = self.lower_pattern(pattern);
                    let bound_names = collect_pattern_bindings(&pat_ir);
                    let else_ir = else_block
                        .as_ref()
                        .map(|eb| self.lower_block(eb))
                        .unwrap_or(IrExpr::Unit);

                    if bound_names.is_empty() {
                        let m = IrExpr::Match {
                            scrutinee: Box::new(val_ir),
                            arms: vec![
                                IrMatchArm {
                                    pattern: pat_ir,
                                    guard: None,
                                    body: IrExpr::Unit,
                                },
                                IrMatchArm {
                                    pattern: IrPattern::Wildcard,
                                    guard: None,
                                    body: else_ir,
                                },
                            ],
                        };
                        ir_stmts.push(IrStmt::Expr(m));
                    } else if bound_names.len() == 1 {
                        let b_name = bound_names[0].clone();
                        let m = IrExpr::Match {
                            scrutinee: Box::new(val_ir),
                            arms: vec![
                                IrMatchArm {
                                    pattern: pat_ir,
                                    guard: None,
                                    body: IrExpr::Var(b_name.clone()),
                                },
                                IrMatchArm {
                                    pattern: IrPattern::Wildcard,
                                    guard: None,
                                    body: else_ir,
                                },
                            ],
                        };
                        self.declare_local(&b_name);
                        ir_stmts.push(IrStmt::Let {
                            name: b_name,
                            value: m,
                        });
                    } else {
                        let tup_tmp = self.fresh_tmp("destruct");
                        let tup_elems = bound_names.iter().cloned().map(IrExpr::Var).collect();
                        let m = IrExpr::Match {
                            scrutinee: Box::new(val_ir),
                            arms: vec![
                                IrMatchArm {
                                    pattern: pat_ir,
                                    guard: None,
                                    body: IrExpr::MakeTuple(tup_elems),
                                },
                                IrMatchArm {
                                    pattern: IrPattern::Wildcard,
                                    guard: None,
                                    body: else_ir,
                                },
                            ],
                        };
                        self.declare_local(&tup_tmp);
                        ir_stmts.push(IrStmt::Let {
                            name: tup_tmp.clone(),
                            value: m,
                        });
                        for (idx, b_name) in bound_names.into_iter().enumerate() {
                            self.declare_local(&b_name);
                            ir_stmts.push(IrStmt::Let {
                                name: b_name,
                                value: IrExpr::CallBuiltin {
                                    group: "Tuple".into(),
                                    method: "get".into(),
                                    type_arg: None,
                                    args: vec![
                                        IrExpr::Var(tup_tmp.clone()),
                                        IrExpr::Int(idx as i64),
                                    ],
                                    writeback: None,
                                },
                            });
                        }
                    }
                }
                ast::Stmt::Var { name, value, .. } => {
                    let val_ir = self.lower_expr(value);
                    self.declare_local(name);
                    ir_stmts.push(IrStmt::Let {
                        name: name.clone(),
                        value: val_ir,
                    });
                }
                ast::Stmt::Assign {
                    target,
                    op,
                    value,
                    span: assign_span,
                } => {
                    let lval = self
                        .lower_lvalue(target)
                        .unwrap_or_else(|| IrLValue::Var("_invalid".into()));
                    let rhs_ir = self.lower_expr(value);
                    let final_val = match op.operator().and_then(IrBinOp::of) {
                        None => rhs_ir,
                        Some(ir_op @ (IrBinOp::Shl | IrBinOp::Shr)) => {
                            binary_at(ir_op, self.lower_expr(target), rhs_ir, *assign_span)
                        }
                        Some(ir_op) => IrExpr::Binary {
                            op: ir_op,
                            lhs: Box::new(self.lower_expr(target)),
                            rhs: Box::new(rhs_ir),
                        },
                    };
                    let assignment = IrStmt::Assign {
                        target: lval,
                        value: final_val,
                    };
                    if matches!(target, ast::Expr::Ident(..)) {
                        ir_stmts.push(assignment);
                    } else {
                        ir_stmts.push(IrStmt::Expr(IrExpr::Located {
                            span: *assign_span,
                            expr: Box::new(IrExpr::Seq(vec![assignment], Box::new(IrExpr::Unit))),
                        }));
                    }
                }
                ast::Stmt::Expr(e) => {
                    let e_ir = self.lower_expr(e);
                    ir_stmts.push(IrStmt::Expr(e_ir));
                }
            }
        }

        let tail_ir = match &block.tail {
            Some(t) => {
                let tail = self.lower_expr(t);
                self.covered(t.span(), tail)
            }
            None => IrExpr::Unit,
        };
        self.pop_scope();

        IrExpr::Seq(ir_stmts, Box::new(tail_ir))
    }

    fn lower_lvalue(&mut self, expr: &ast::Expr) -> Option<IrLValue> {
        match expr {
            ast::Expr::Ident(name, _) => Some(IrLValue::Var(name.clone())),
            ast::Expr::SelfVal(_) => Some(IrLValue::Var("self".into())),
            ast::Expr::Field { base, field, .. } => Some(IrLValue::Field {
                base: Box::new(self.lower_lvalue(base)?),
                field: field.clone(),
            }),
            ast::Expr::Index { base, index, .. } => Some(IrLValue::Index {
                base: Box::new(self.lower_lvalue(base)?),
                index: Box::new(self.lower_expr(index)),
            }),
            _ => None,
        }
    }

    fn lower_expr(&mut self, expr: &ast::Expr) -> IrExpr {
        match expr {
            ast::Expr::Unit(_) => IrExpr::Unit,
            ast::Expr::Int(n, _) => IrExpr::Int(*n),
            ast::Expr::Float(v, _) => IrExpr::Float(*v),
            ast::Expr::Decimal(s, _) => {
                IrExpr::Decimal(Decimal::parse(s).unwrap_or_else(|| Decimal::from_int(0)))
            }
            ast::Expr::Bool(b, _) => IrExpr::Bool(*b),
            ast::Expr::String(s, _) => IrExpr::String(s.clone()),
            ast::Expr::Interpolated(parts, _) => {
                let lowered = parts
                    .iter()
                    .map(|p| match p {
                        ast::InterpPart::Literal(s) => IrExpr::String(s.clone()),
                        ast::InterpPart::Expr(e) => self.lower_expr(e),
                    })
                    .collect();
                IrExpr::Concat(lowered)
            }
            ast::Expr::SelfVal(_) => IrExpr::Var("self".into()),
            ast::Expr::Ident(name, _) => {
                if name == "None" {
                    return IrExpr::MakeOption(None);
                }
                if self.is_local(name) {
                    return IrExpr::Var(name.clone());
                }
                if self.const_names.contains(name)
                    && let Some(&fid) = self.fn_by_name.get(name)
                {
                    return IrExpr::CallFn {
                        func_id: fid,
                        args: Vec::new(),
                    };
                }
                if let Some(&fid) = self.fn_by_name.get(name) {
                    return IrExpr::MakeClosure {
                        func_id: fid,
                        captures: Vec::new(),
                    };
                }
                IrExpr::Var(name.clone())
            }
            ast::Expr::Path(segs, _) => {
                if segs.len() == 2 {
                    return IrExpr::MakeEnum {
                        enum_name: segs[0].clone(),
                        variant: segs[1].clone(),
                        payload: IrEnumPayload::Unit,
                    };
                }
                IrExpr::Unit
            }
            ast::Expr::Tuple(elems, _) => {
                IrExpr::MakeTuple(elems.iter().map(|e| self.lower_expr(e)).collect())
            }
            ast::Expr::List(elems, _) => {
                IrExpr::MakeList(elems.iter().map(|e| self.lower_expr(e)).collect())
            }
            ast::Expr::Map(entries, _) => IrExpr::MakeMap(
                entries
                    .iter()
                    .map(|(k, v)| (self.lower_expr(k), self.lower_expr(v)))
                    .collect(),
            ),
            ast::Expr::Block(b) if b.stmts.is_empty() && b.tail.is_none() => {
                // Empty `{}` works as both an empty Map and Unit—represent empty `{}` when assigned to a Map cleanly via empty MakeMap?
                // Wait: in RustScript, empty `{}` in expression position (`var labels: Map<String, String> = {}`) vs empty function body `fn foo() {}`!
                // An empty MakeMap vs Unit: notice in `SPEC.md`, empty `{}` is ONLY written as an expression when constructing an empty Map (`var m = {}`), whereas empty blocks as statements return ignored values! Wait: what if `fn noop() {}` has expected return `Unit`? Let's check: in `lower_fn`, empty body returns `Unit` if `b.stmts.is_empty() && b.tail.is_none()`, unless inside an expression like `var m: Map<...> = {}`! Even simpler: in `ast::Stmt::Var` / `ast::Stmt::Let`, if `ty` is `Some(TypeExpr::Named { name: "Map", .. })` and `value` is empty `Block`, emit `IrExpr::MakeMap(vec![])`! Let's handle BOTH!
                IrExpr::MakeMap(Vec::new())
            }
            ast::Expr::Block(b) => self.lower_block(b),
            ast::Expr::StructLit {
                path,
                spread,
                fields,
                span,
                ..
            } => IrExpr::Located {
                span: *span,
                expr: Box::new(self.lower_struct_or_enum_lit(path, spread.as_deref(), fields)),
            },
            ast::Expr::Unary {
                op, expr: inner, ..
            } => IrExpr::Unary {
                op: *op,
                expr: Box::new(self.lower_expr(inner)),
            },
            ast::Expr::Range { start, end, .. } => IrExpr::Range {
                start: Box::new(self.lower_expr(start)),
                end: Box::new(self.lower_expr(end)),
            },
            ast::Expr::Binary { op, lhs, rhs, span } => {
                if *op == BinOp::NullCoalesce {
                    // Desugar `lhs ?? rhs` -> `match lhs { Some($v) => $v, None => rhs }`
                    let v_name = self.fresh_tmp("coal");
                    let lhs_ir = self.lower_expr(lhs);
                    let rhs_ir = self.lower_expr(rhs);
                    return IrExpr::Match {
                        scrutinee: Box::new(lhs_ir),
                        arms: vec![
                            IrMatchArm {
                                pattern: IrPattern::OptionSome(Box::new(IrPattern::Bind(
                                    v_name.clone(),
                                ))),
                                guard: None,
                                body: IrExpr::Var(v_name),
                            },
                            IrMatchArm {
                                pattern: IrPattern::OptionNone,
                                guard: None,
                                body: rhs_ir,
                            },
                        ],
                    };
                }
                let ir_op = IrBinOp::of(*op).expect("`??` is lowered above");
                let lhs = self.lower_expr(lhs);
                let rhs = self.lower_expr(rhs);
                binary_at(ir_op, lhs, rhs, *span)
            }
            ast::Expr::Field {
                base,
                field,
                optional,
                span,
            } => {
                let base_ir = self.lower_expr(base);
                if *optional {
                    if self.env.try_chain_spans.contains(span) {
                        return IrExpr::GetField {
                            base: Box::new(IrExpr::Try {
                                expr: Box::new(base_ir),
                                in_test: self.in_test,
                            }),
                            field: field.clone(),
                        };
                    }
                    // Desugar `base?.field` on `Option`
                    let v_name = self.fresh_tmp("optf");
                    IrExpr::Match {
                        scrutinee: Box::new(base_ir),
                        arms: vec![
                            IrMatchArm {
                                pattern: IrPattern::OptionSome(Box::new(IrPattern::Bind(
                                    v_name.clone(),
                                ))),
                                guard: None,
                                body: IrExpr::CallBuiltin {
                                    group: "Option".into(),
                                    method: "wrap_non_opt".into(),
                                    type_arg: None,
                                    args: vec![IrExpr::GetField {
                                        base: Box::new(IrExpr::Var(v_name)),
                                        field: field.clone(),
                                    }],
                                    writeback: None,
                                },
                            },
                            IrMatchArm {
                                pattern: IrPattern::OptionNone,
                                guard: None,
                                body: IrExpr::MakeOption(None),
                            },
                        ],
                    }
                } else {
                    IrExpr::GetField {
                        base: Box::new(base_ir),
                        field: field.clone(),
                    }
                }
            }
            ast::Expr::Index { base, index, span } if self.env.place_index_spans.contains(span) => {
                IrExpr::IndexExisting {
                    base: Box::new(self.lower_expr(base)),
                    index: Box::new(self.lower_expr(index)),
                }
            }
            ast::Expr::Index { base, index, .. } => IrExpr::Index {
                base: Box::new(self.lower_expr(base)),
                index: Box::new(self.lower_expr(index)),
            },
            ast::Expr::Call {
                callee,
                type_args,
                args,
                span,
                ..
            } => {
                let call = self.lower_call(callee, type_args, args);
                if matches!(callee.as_ref(), ast::Expr::Ident(name, _) if matches!(name.as_str(), "assert" | "assert_eq"))
                {
                    IrExpr::Located {
                        span: *span,
                        expr: Box::new(call),
                    }
                } else {
                    call
                }
            }
            ast::Expr::MethodCall {
                receiver,
                method,
                optional,
                type_args,
                args,
                span,
            } => {
                let call =
                    self.lower_method_call(receiver, method, *optional, type_args, args, *span);
                IrExpr::Located {
                    span: *span,
                    expr: Box::new(call),
                }
            }
            ast::Expr::Try(inner, _) => IrExpr::Try {
                expr: Box::new(self.lower_expr(inner)),
                in_test: self.in_test,
            },
            ast::Expr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => IrExpr::If {
                cond: Box::new(self.lower_expr(cond)),
                then_br: Box::new(self.lower_block(then_branch)),
                else_br: Box::new(
                    else_branch
                        .as_ref()
                        .map(|e| self.lower_expr(e))
                        .unwrap_or(IrExpr::Unit),
                ),
            },
            ast::Expr::For {
                binding,
                iter,
                body,
                span,
            } => {
                let iter_ir = self.lower_expr(iter);
                self.push_scope();
                let pat_ir = self.lower_pattern(binding);
                for b in collect_pattern_bindings(&pat_ir) {
                    self.declare_local(&b);
                }
                let body_ir = self.lower_block(body);
                self.pop_scope();
                let collect_list = self.env.list_for_spans.contains(span);
                IrExpr::ForLoop {
                    iter: Box::new(iter_ir),
                    binding: pat_ir,
                    body: Box::new(body_ir),
                    collect_list,
                }
            }
            ast::Expr::Match {
                scrutinee, arms, ..
            } => {
                let scrut_ir = self.lower_expr(scrutinee);
                let mut ir_arms = Vec::with_capacity(arms.len());
                for arm in arms {
                    self.push_scope();
                    let pat_ir = self.lower_pattern(&arm.pattern);
                    for b in collect_pattern_bindings(&pat_ir) {
                        self.declare_local(&b);
                    }
                    let guard_ir = arm.guard.as_ref().map(|g| self.lower_expr(g));
                    let body_ir = self.lower_expr(&arm.body);
                    let body_ir = if matches!(arm.body, ast::Expr::Block(_)) {
                        body_ir
                    } else {
                        self.covered(arm.body.span(), body_ir)
                    };
                    self.pop_scope();
                    ir_arms.push(IrMatchArm {
                        pattern: pat_ir,
                        guard: guard_ir,
                        body: body_ir,
                    });
                }
                IrExpr::Match {
                    scrutinee: Box::new(scrut_ir),
                    arms: ir_arms,
                }
            }
            ast::Expr::Closure { params, body, .. } => {
                let outer_locals = self.all_visible_locals();
                let param_names: Vec<String> = params.iter().map(|p| p.name.clone()).collect();
                let fid = self.reserve_func("<closure>".into());

                self.push_scope();
                for p in &param_names {
                    self.declare_local(p);
                }
                let body_ir = self.lower_block(body);
                self.pop_scope();

                // Compute free variables referenced by body that come from enclosing local scopes
                let mut referenced = BTreeSet::new();
                collect_free_vars(&body_ir, &mut referenced);
                let captures: Vec<String> = outer_locals
                    .into_iter()
                    .filter(|v| !param_names.contains(v) && referenced.contains(v))
                    .collect();

                self.functions[fid].params = param_names;
                self.functions[fid].captures = captures.clone();
                self.functions[fid].body = body_ir;

                IrExpr::MakeClosure {
                    func_id: fid,
                    captures,
                }
            }
            ast::Expr::Mock {
                capability,
                arms,
                body,
                ..
            } => {
                let mut handlers = Vec::new();
                let mut shared = BTreeSet::new();
                for arm in arms {
                    let outer_locals = self.all_visible_locals();
                    let fid = self.reserve_func(format!("mock::{capability}::{}", arm.method));
                    self.push_scope();
                    for p in &arm.params {
                        self.declare_local(p);
                    }
                    let arm_body = self.lower_expr(&arm.body);
                    self.pop_scope();

                    let mut referenced = BTreeSet::new();
                    collect_free_vars(&arm_body, &mut referenced);
                    let captures: Vec<String> = outer_locals
                        .into_iter()
                        .filter(|v| !arm.params.contains(v) && referenced.contains(v))
                        .collect();

                    let written = collect_written_vars(&arm_body);
                    shared.extend(
                        captures
                            .iter()
                            .filter(|name| written.contains(*name))
                            .cloned(),
                    );

                    self.functions[fid].params = arm.params.clone();
                    self.functions[fid].captures = captures.clone();
                    self.functions[fid].body = arm_body;

                    handlers.push((
                        arm.method.clone(),
                        IrExpr::MakeClosure {
                            func_id: fid,
                            captures,
                        },
                    ));
                }
                let body_ir = self.lower_block(body);
                IrExpr::Mock {
                    capability: capability.clone(),
                    handlers,
                    shared: shared.into_iter().collect(),
                    body: Box::new(body_ir),
                }
            }
            ast::Expr::Html(el) => self.lower_html(el),
            ast::Expr::Return(val, _) => IrExpr::Return(Box::new(
                val.as_ref()
                    .map(|e| self.lower_expr(e))
                    .unwrap_or(IrExpr::Unit),
            )),
            ast::Expr::Break(_) => IrExpr::Break,
            ast::Expr::Continue(_) => IrExpr::Continue,
        }
    }

    fn lower_html(&mut self, el: &ast::HtmlElement) -> IrExpr {
        let attrs = el
            .attrs
            .iter()
            .map(|a| {
                let from_program = !matches!(a.value, ast::Expr::String(..));
                (
                    a.name.clone(),
                    self.lower_expr(&a.value),
                    from_program && is_url_attribute(&a.name),
                )
            })
            .collect();
        let children = el
            .children
            .iter()
            .map(|c| match c {
                ast::HtmlChild::Text(s, _) => IrHtmlChild::Text(s.clone()),
                ast::HtmlChild::Element(sub) => IrHtmlChild::Expr(self.lower_html(sub)),
                ast::HtmlChild::Expr(e) => IrHtmlChild::Expr(self.lower_expr(e)),
            })
            .collect();
        IrExpr::MakeHtml {
            tag: el.tag.clone(),
            attrs,
            children,
        }
    }

    fn lower_struct_or_enum_lit(
        &mut self,
        path: &[String],
        spread: Option<&ast::Expr>,
        fields: &[ast::StructInitField],
    ) -> IrExpr {
        if path.len() == 1 {
            let s_name = &path[0];
            let Some(s_info) = self.env.structs.get(s_name).cloned() else {
                return IrExpr::Unit;
            };

            if let Some(sp) = spread {
                let mut stmts = Vec::new();
                // A copy of the spread value with the given fields replaced:
                // what a leaf keeps inside a value (the producer of an SSE
                // stream in a `Response`) stays with it.
                let tmp = self.fresh_tmp("spread");
                let sp_ir = self.lower_expr(sp);
                stmts.push(IrStmt::Let {
                    name: tmp.clone(),
                    value: sp_ir,
                });
                for decl_f in &s_info.fields {
                    if let Some(given) = fields.iter().find(|f| f.name == decl_f.name) {
                        let value = self.lower_expr(&given.value);
                        stmts.push(IrStmt::Assign {
                            target: IrLValue::Field {
                                base: Box::new(IrLValue::Var(tmp.clone())),
                                field: decl_f.name.clone(),
                            },
                            value,
                        });
                    }
                }
                return IrExpr::Seq(stmts, Box::new(IrExpr::Var(tmp)));
            }

            let mut ordered_fields = Vec::with_capacity(s_info.fields.len());
            for decl_f in &s_info.fields {
                if let Some(given) = fields.iter().find(|f| f.name == decl_f.name) {
                    ordered_fields.push((decl_f.name.clone(), self.lower_expr(&given.value)));
                } else if let Some(def_e) = &decl_f.default_expr {
                    ordered_fields.push((decl_f.name.clone(), self.lower_default(def_e)));
                } else {
                    ordered_fields.push((decl_f.name.clone(), IrExpr::Unit));
                }
            }

            IrExpr::MakeStruct {
                name: s_name.clone(),
                fields: ordered_fields,
            }
        } else {
            let e_name = &path[0];
            let v_name = &path[1];
            let mut lowered_fields = Vec::new();
            if let Some(e_info) = self.env.enums.get(e_name)
                && let Some(rsc_typeck::VariantInfo::Struct(v_fields)) = e_info.variants.get(v_name)
            {
                for df in v_fields {
                    if let Some(given) = fields.iter().find(|f| f.name == df.name) {
                        lowered_fields.push((df.name.clone(), self.lower_expr(&given.value)));
                    } else if let Some(def_e) = &df.default_expr {
                        lowered_fields.push((df.name.clone(), self.lower_default(def_e)));
                    }
                }
            }
            IrExpr::MakeEnum {
                enum_name: e_name.clone(),
                variant: v_name.clone(),
                payload: IrEnumPayload::Struct(lowered_fields),
            }
        }
    }

    /// A function without parameters that computes the default `expr` of
    /// the field `field` (`Struct.field`, `Enum::Variant.field`).
    fn default_function(&mut self, field: &str, expr: &ast::Expr) -> FuncId {
        let id = self.reserve_func(format!("<default of {field}>"));
        self.in_test = false;
        let body = self.lower_default(expr);
        self.functions[id].body = body;
        id
    }

    /// A default is written where the function or struct is declared, so
    /// the locals of the caller are not in scope for it.
    fn lower_default(&mut self, expr: &ast::Expr) -> IrExpr {
        let caller_scopes = std::mem::replace(&mut self.local_scopes, vec![BTreeSet::new()]);
        let lowered = self.lower_expr(expr);
        self.local_scopes = caller_scopes;
        lowered
    }

    fn fill_default_args(
        &mut self,
        params: &[rsc_typeck::ParamInfo],
        args: &[ast::CallArg],
    ) -> Vec<IrExpr> {
        let mut slots: Vec<Option<IrExpr>> = vec![None; params.len()];
        for (slot, arg) in slots.iter_mut().zip(args) {
            *slot = Some(self.lower_expr(&arg.value));
        }
        for (i, p) in params.iter().enumerate() {
            if slots[i].is_none() {
                let caller_scopes =
                    std::mem::replace(&mut self.local_scopes, vec![BTreeSet::new()]);
                slots[i] = Some(
                    p.default_expr
                        .as_ref()
                        .map(|d| self.lower_expr(d))
                        .unwrap_or(IrExpr::Unit),
                );
                self.local_scopes = caller_scopes;
            }
        }
        slots
            .into_iter()
            .map(|s| s.unwrap_or(IrExpr::Unit))
            .collect()
    }

    fn lower_call(
        &mut self,
        callee: &ast::Expr,
        _type_args: &[ast::TypeExpr],
        args: &[ast::CallArg],
    ) -> IrExpr {
        if let ast::Expr::Ident(name, _) = callee
            && !self.is_local(name)
        {
            match name.as_str() {
                "Some" => {
                    let inner = args
                        .first()
                        .map(|a| self.lower_expr(&a.value))
                        .unwrap_or(IrExpr::Unit);
                    return IrExpr::MakeOption(Some(Box::new(inner)));
                }
                "Ok" => {
                    let inner = args
                        .first()
                        .map(|a| self.lower_expr(&a.value))
                        .unwrap_or(IrExpr::Unit);
                    return IrExpr::MakeResult {
                        is_ok: true,
                        val: Box::new(inner),
                    };
                }
                "Err" => {
                    let inner = args
                        .first()
                        .map(|a| self.lower_expr(&a.value))
                        .unwrap_or(IrExpr::Unit);
                    return IrExpr::MakeResult {
                        is_ok: false,
                        val: Box::new(inner),
                    };
                }
                "concurrent" => {
                    let mut ir_args = Vec::with_capacity(args.len());
                    for a in args {
                        if self.env.concurrent_thunk_spans.contains(&a.span) {
                            let outer_locals = self.all_visible_locals();
                            let fid = self.reserve_func("<concurrent_thunk>".into());
                            let body_ir = self.lower_expr(&a.value);
                            let mut referenced = BTreeSet::new();
                            collect_free_vars(&body_ir, &mut referenced);
                            let captures: Vec<String> = outer_locals
                                .into_iter()
                                .filter(|v| referenced.contains(v))
                                .collect();
                            self.functions[fid].params = Vec::new();
                            self.functions[fid].captures = captures.clone();
                            self.functions[fid].body = body_ir;
                            ir_args.push(IrExpr::MakeClosure {
                                func_id: fid,
                                captures,
                            });
                        } else {
                            ir_args.push(self.lower_expr(&a.value));
                        }
                    }
                    return IrExpr::CallBuiltin {
                        group: "Core".into(),
                        method: name.clone(),
                        type_arg: None,
                        args: ir_args,
                        writeback: None,
                    };
                }
                "fuzz" => {
                    let input = match callee {
                        ast::Expr::Ident(_, name_span) => self.env.fuzz_inputs.get(name_span),
                        _ => None,
                    };
                    let ir_args = args.iter().map(|a| self.lower_expr(&a.value)).collect();
                    return IrExpr::CallBuiltin {
                        group: "Core".into(),
                        method: name.clone(),
                        type_arg: input.cloned(),
                        args: ir_args,
                        writeback: None,
                    };
                }
                "print" | "println" | "assert" | "assert_eq" | "skip" | "concurrent_each" => {
                    let ir_args = args.iter().map(|a| self.lower_expr(&a.value)).collect();
                    return IrExpr::CallBuiltin {
                        group: "Core".into(),
                        method: name.clone(),
                        type_arg: None,
                        args: ir_args,
                        writeback: None,
                    };
                }
                _ => {}
            }

            if let Some(&fid) = self.fn_by_name.get(name) {
                let ordered = if let Some(fn_info) = self.env.functions.get(name) {
                    self.fill_default_args(&fn_info.params, args)
                } else {
                    args.iter().map(|a| self.lower_expr(&a.value)).collect()
                };
                return IrExpr::CallFn {
                    func_id: fid,
                    args: ordered,
                };
            }
        }

        if let ast::Expr::Path(segs, _) = callee
            && segs.len() == 2
        {
            let ir_args = args.iter().map(|a| self.lower_expr(&a.value)).collect();
            return IrExpr::MakeEnum {
                enum_name: segs[0].clone(),
                variant: segs[1].clone(),
                payload: IrEnumPayload::Tuple(ir_args),
            };
        }

        let callee_ir = self.lower_expr(callee);
        let ir_args = args.iter().map(|a| self.lower_expr(&a.value)).collect();
        IrExpr::CallValue {
            callee: Box::new(callee_ir),
            args: ir_args,
        }
    }

    /// What `impl` methods are filed under: the type, or for a built-in type
    /// the module that adds the methods as well.
    fn impl_owner(&self, imp: &ast::ImplDecl) -> String {
        if rsc_typeck::is_extendable_type(&imp.target)
            && !self.env.structs.contains_key(&imp.target)
            && !self.env.enums.contains_key(&imp.target)
        {
            rsc_typeck::extension_owner(imp)
        } else {
            imp.target.clone()
        }
    }

    /// The call of an extension method that has a body, as a call of its
    /// function with the receiver first.
    fn extension_call(
        &mut self,
        receiver: IrExpr,
        method: &str,
        args: &[ast::CallArg],
        span: rsc_diagnostics::Span,
    ) -> Option<IrExpr> {
        let call = self.env.extension_calls.get(&span)?.clone();
        let &(func_id, _) = self
            .method_ids
            .get(&(call.owner.clone(), method.to_string()))?;
        let params = self
            .env
            .extensions
            .get(&(call.type_name, method.to_string()))
            .and_then(|all| all.iter().find(|known| known.owner == call.owner))
            .map(|known| known.info.params.clone());
        let ordered = match params {
            Some(params) => self.fill_default_args(&params, args),
            None => args.iter().map(|a| self.lower_expr(&a.value)).collect(),
        };
        let mut all = vec![receiver];
        all.extend(ordered);
        Some(IrExpr::CallFn { func_id, args: all })
    }

    fn lower_method_call(
        &mut self,
        receiver: &ast::Expr,
        method: &str,
        optional: bool,
        type_args: &[ast::TypeExpr],
        args: &[ast::CallArg],
        span: rsc_diagnostics::Span,
    ) -> IrExpr {
        let first_type_arg = type_args.first().map(|te| self.lower_simple_type(te));
        // Written or inferred, the type arguments typeck resolved for a call
        // whose leaf decodes into one of them.
        let resolved_type_args = self.env.call_type_args.get(&span).cloned();

        // 1. Static / Capability calls: `Int.parse`, `Decimal.from_int`, `json::encode`, `Sql.query`
        if !optional
            && let ast::Expr::Ident(target, _) = receiver
            && !self.is_local(target)
        {
            // The functions of `std/json` are the built-in group `Json`.
            let builtin_group = match target.as_str() {
                "Bool" | "Int" | "Float" | "Decimal" | "BigInt" | "String" | "Bytes"
                | "DateTime" | "Date" | "Duration" | "Zone" => Some(target.as_str()),
                JSON_FUNCTIONS => Some("Json"),
                _ => None,
            };
            if let Some(group) = builtin_group {
                let ir_args = args.iter().map(|a| self.lower_expr(&a.value)).collect();
                let type_arg = resolved_type_args
                    .and_then(|resolved| resolved.into_iter().next())
                    .or(first_type_arg);
                return IrExpr::CallBuiltin {
                    group: group.to_string(),
                    method: method.to_string(),
                    type_arg,
                    args: ir_args,
                    writeback: None,
                };
            }
            if let Some(cap_methods) = self.env.capabilities.get(target) {
                let info = cap_methods.get(method);
                let ordered = if let Some(m_info) = info {
                    self.fill_default_args(&m_info.params, args)
                } else {
                    args.iter().map(|a| self.lower_expr(&a.value)).collect()
                };
                let lowered: Vec<Ty> = resolved_type_args.unwrap_or_else(|| {
                    type_args
                        .iter()
                        .map(|te| self.lower_simple_type(te))
                        .collect()
                });
                let (type_arg, ret_ty) = match info {
                    Some(m_info) if !m_info.type_params.is_empty() && !lowered.is_empty() => {
                        let decoded = m_info
                            .type_params
                            .iter()
                            .position(|param| mentions_param(&m_info.ret, param))
                            .and_then(|index| lowered.get(index).cloned())
                            .or(first_type_arg);
                        let ret = substitute_params(&m_info.ret, &m_info.type_params, &lowered);
                        (decoded, Some(ret))
                    }
                    _ => (first_type_arg, None),
                };
                return self.capability_call(target, method, type_arg, ret_ty, info, ordered);
            }
            if let Some(&(fid, _)) = self.method_ids.get(&(target.clone(), method.to_string())) {
                let ordered = if let Some(m_info) =
                    self.env.methods.get(&(target.clone(), method.to_string()))
                {
                    self.fill_default_args(&m_info.params, args)
                } else {
                    args.iter().map(|a| self.lower_expr(&a.value)).collect()
                };
                return IrExpr::CallFn {
                    func_id: fid,
                    args: ordered,
                };
            }
        }

        // 2. Desugar `recv?.method(...)`
        if optional {
            if self.env.try_chain_spans.contains(&span) {
                let recv_ir = self.lower_expr(receiver);
                let tried = IrExpr::Try {
                    expr: Box::new(recv_ir.clone()),
                    in_test: self.in_test,
                };
                if let Some(call) = self.extension_call(tried, method, args, span) {
                    return call;
                }
                let receiver = IrExpr::Try {
                    expr: Box::new(recv_ir),
                    in_test: self.in_test,
                };
                return self.native_method_call(receiver, method, first_type_arg, None, args, span);
            }
            let v_name = self.fresh_tmp("optm");
            let recv_ir = self.lower_expr(receiver);
            let inner_call =
                match self.extension_call(IrExpr::Var(v_name.clone()), method, args, span) {
                    Some(call) => call,
                    None => self.native_method_call(
                        IrExpr::Var(v_name.clone()),
                        method,
                        first_type_arg,
                        None,
                        args,
                        span,
                    ),
                };
            return IrExpr::Match {
                scrutinee: Box::new(recv_ir),
                arms: vec![
                    IrMatchArm {
                        pattern: IrPattern::OptionSome(Box::new(IrPattern::Bind(v_name))),
                        guard: None,
                        body: IrExpr::CallBuiltin {
                            group: "Option".into(),
                            method: "wrap_non_opt".into(),
                            type_arg: None,
                            args: vec![inner_call],
                            writeback: None,
                        },
                    },
                    IrMatchArm {
                        pattern: IrPattern::OptionNone,
                        guard: None,
                        body: IrExpr::MakeOption(None),
                    },
                ],
            };
        }

        let writeback = self.lower_lvalue(receiver);
        let recv_ir = self.lower_expr(receiver);
        if let Some(call) = self.extension_call(recv_ir.clone(), method, args, span) {
            return call;
        }
        self.native_method_call(recv_ir, method, first_type_arg, writeback, args, span)
    }

    fn lower_simple_type(&self, te: &ast::TypeExpr) -> Ty {
        match te {
            ast::TypeExpr::Unit(_) => Ty::Unit,
            ast::TypeExpr::Optional(inner, _) => {
                Ty::Option(Box::new(self.lower_simple_type(inner)))
            }
            ast::TypeExpr::Tuple(ts, _) => {
                Ty::Tuple(ts.iter().map(|t| self.lower_simple_type(t)).collect())
            }
            ast::TypeExpr::Named { name, args, .. } => {
                let lowered: Vec<Ty> = args.iter().map(|a| self.lower_simple_type(a)).collect();
                match name.as_str() {
                    "Int" => Ty::Int,
                    "Float" => Ty::Float,
                    "Decimal" => Ty::Decimal,
                    "BigInt" => Ty::BigInt,
                    "Bool" => Ty::Bool,
                    "String" => Ty::String,
                    "Bytes" => Ty::Bytes,
                    "DateTime" => Ty::DateTime,
                    "Date" => Ty::Date,
                    "Duration" => Ty::Duration,
                    "Zone" => Ty::Zone,
                    "Html" => Ty::Html,
                    "Json" => Ty::Json,
                    "List" if lowered.len() == 1 => Ty::List(Box::new(lowered[0].clone())),

                    "Map" if lowered.len() == 2 => {
                        Ty::Map(Box::new(lowered[0].clone()), Box::new(lowered[1].clone()))
                    }
                    other if self.env.structs.contains_key(other) => Ty::Struct {
                        name: other.to_string(),
                        args: lowered,
                    },
                    other if self.env.interfaces.contains_key(other) => Ty::Interface {
                        name: other.to_string(),
                        args: lowered,
                    },
                    other => Ty::Enum {
                        name: other.to_string(),
                        args: lowered,
                    },
                }
            }
            ast::TypeExpr::Fn { .. } => Ty::Unit,
        }
    }

    fn lower_pattern(&mut self, pat: &ast::Pattern) -> IrPattern {
        match pat {
            ast::Pattern::Wildcard(_) => IrPattern::Wildcard,
            ast::Pattern::Ident(name, _) => IrPattern::Bind(name.clone()),
            ast::Pattern::Literal(e) => match e.as_ref() {
                ast::Expr::Bool(b, _) => IrPattern::Bool(*b),
                ast::Expr::Int(n, _) => IrPattern::Int(*n),
                ast::Expr::String(s, _) => IrPattern::String(s.clone()),
                _ => IrPattern::Wildcard,
            },
            ast::Pattern::Tuple(ps, _) => {
                IrPattern::Tuple(ps.iter().map(|p| self.lower_pattern(p)).collect())
            }
            ast::Pattern::List {
                elements, has_rest, ..
            } => IrPattern::List {
                elements: elements.iter().map(|p| self.lower_pattern(p)).collect(),
                has_rest: *has_rest,
            },
            ast::Pattern::Variant { path, kind, .. } => {
                if path.len() == 1 {
                    match (path[0].as_str(), kind) {
                        ("None", ast::VariantPatternKind::Unit) => return IrPattern::OptionNone,
                        ("Some", ast::VariantPatternKind::Tuple(args)) if args.len() == 1 => {
                            return IrPattern::OptionSome(Box::new(self.lower_pattern(&args[0])));
                        }
                        ("Ok", ast::VariantPatternKind::Tuple(args)) if args.len() == 1 => {
                            return IrPattern::ResultOk(Box::new(self.lower_pattern(&args[0])));
                        }
                        ("Err", ast::VariantPatternKind::Tuple(args)) if args.len() == 1 => {
                            return IrPattern::ResultErr(Box::new(self.lower_pattern(&args[0])));
                        }
                        _ => {}
                    }
                }

                let (enum_name, variant) = if path.len() == 2 {
                    (Some(path[0].clone()), path[1].clone())
                } else {
                    (None, path[0].clone())
                };
                let payload = match kind {
                    ast::VariantPatternKind::Unit => IrEnumPatternPayload::Unit,
                    ast::VariantPatternKind::Tuple(ps) => IrEnumPatternPayload::Tuple(
                        ps.iter().map(|p| self.lower_pattern(p)).collect(),
                    ),
                    ast::VariantPatternKind::Struct { fields, .. } => IrEnumPatternPayload::Struct(
                        fields
                            .iter()
                            .map(|fp| {
                                let sub = fp
                                    .pattern
                                    .as_ref()
                                    .map(|p| self.lower_pattern(p))
                                    .unwrap_or_else(|| IrPattern::Bind(fp.name.clone()));
                                (fp.name.clone(), sub)
                            })
                            .collect(),
                    ),
                };
                IrPattern::Enum {
                    enum_name,
                    variant,
                    payload,
                }
            }
        }
    }
}

fn collect_pattern_bindings(pat: &IrPattern) -> Vec<String> {
    let mut out = Vec::new();
    fn rec(p: &IrPattern, out: &mut Vec<String>) {
        match p {
            IrPattern::Bind(name) => out.push(name.clone()),
            IrPattern::Tuple(ps) | IrPattern::List { elements: ps, .. } => {
                for sub in ps {
                    rec(sub, out);
                }
            }
            IrPattern::OptionSome(sub) | IrPattern::ResultOk(sub) | IrPattern::ResultErr(sub) => {
                rec(sub, out)
            }
            IrPattern::Enum { payload, .. } => match payload {
                IrEnumPatternPayload::Unit => {}
                IrEnumPatternPayload::Tuple(ps) => {
                    for sub in ps {
                        rec(sub, out);
                    }
                }
                IrEnumPatternPayload::Struct(fs) => {
                    for (_, sub) in fs {
                        rec(sub, out);
                    }
                }
            },
            _ => {}
        }
    }
    rec(pat, &mut out);
    out
}

/// The variables an expression reads or writes that it does not declare
/// itself (an over-approximation: a name declared inside is included too).
pub fn collect_free_vars(expr: &IrExpr, out: &mut BTreeSet<String>) {
    walk_vars(expr, out, &mut BTreeSet::new());
}

/// The variables an expression assigns to, changes through an index or a
/// field, or calls a changing method on.
pub fn collect_written_vars(expr: &IrExpr) -> BTreeSet<String> {
    let mut written = BTreeSet::new();
    walk_vars(expr, &mut BTreeSet::new(), &mut written);
    written
}

fn lval_root(target: &IrLValue) -> &str {
    match target {
        IrLValue::Var(name) => name,
        IrLValue::Field { base, .. } | IrLValue::Index { base, .. } => lval_root(base),
    }
}

fn walk_vars(expr: &IrExpr, out: &mut BTreeSet<String>, written: &mut BTreeSet<String>) {
    match expr {
        IrExpr::Var(name) => {
            out.insert(name.clone());
        }
        IrExpr::MakeTuple(es) | IrExpr::MakeList(es) | IrExpr::Concat(es) => {
            for e in es {
                walk_vars(e, out, written);
            }
        }
        IrExpr::MakeMap(kvs) => {
            for (k, v) in kvs {
                walk_vars(k, out, written);
                walk_vars(v, out, written);
            }
        }
        IrExpr::MakeStruct { fields, .. } => {
            for (_, v) in fields {
                walk_vars(v, out, written);
            }
        }
        IrExpr::MakeEnum { payload, .. } => match payload {
            IrEnumPayload::Unit => {}
            IrEnumPayload::Tuple(es) => {
                for e in es {
                    walk_vars(e, out, written);
                }
            }
            IrEnumPayload::Struct(fs) => {
                for (_, v) in fs {
                    walk_vars(v, out, written);
                }
            }
        },
        IrExpr::MakeOption(Some(e)) | IrExpr::MakeResult { val: e, .. } | IrExpr::Return(e) => {
            walk_vars(e, out, written);
        }
        IrExpr::MakeHtml {
            attrs, children, ..
        } => {
            for (_, v, _) in attrs {
                walk_vars(v, out, written);
            }
            for c in children {
                if let IrHtmlChild::Expr(e) = c {
                    walk_vars(e, out, written);
                }
            }
        }
        IrExpr::MakeClosure { captures, .. } => {
            out.extend(captures.iter().cloned());
        }
        IrExpr::Unary { expr: e, .. }
        | IrExpr::Located { expr: e, .. }
        | IrExpr::GetField { base: e, .. }
        | IrExpr::Try { expr: e, .. } => walk_vars(e, out, written),
        IrExpr::Binary { lhs, rhs, .. }
        | IrExpr::Range {
            start: lhs,
            end: rhs,
        }
        | IrExpr::Index {
            base: lhs,
            index: rhs,
        }
        | IrExpr::IndexExisting {
            base: lhs,
            index: rhs,
        } => {
            walk_vars(lhs, out, written);
            walk_vars(rhs, out, written);
        }
        IrExpr::CallFn { args, .. } | IrExpr::CallCapability { args, .. } => {
            for a in args {
                walk_vars(a, out, written);
            }
        }
        IrExpr::CallBuiltin {
            args, writeback, ..
        } => {
            if let Some(target) = writeback {
                written.insert(lval_root(target).to_string());
            }
            for a in args {
                walk_vars(a, out, written);
            }
        }
        IrExpr::CallValue { callee, args } => {
            walk_vars(callee, out, written);
            for a in args {
                walk_vars(a, out, written);
            }
        }
        IrExpr::CallMethod {
            receiver,
            args,
            writeback,
            ..
        }
        | IrExpr::CallMethodByName {
            receiver,
            args,
            writeback,
            ..
        } => {
            if let Some(target) = writeback {
                written.insert(lval_root(target).to_string());
            }
            walk_vars(receiver, out, written);
            for a in args {
                walk_vars(a, out, written);
            }
        }
        IrExpr::Seq(stmts, tail) => {
            for s in stmts {
                match s {
                    IrStmt::Let { value, .. } | IrStmt::Expr(value) => {
                        walk_vars(value, out, written)
                    }
                    IrStmt::Assign { target, value } => {
                        written.insert(lval_root(target).to_string());
                        collect_lval_vars(target, out);
                        walk_vars(value, out, written);
                    }
                }
            }
            walk_vars(tail, out, written);
        }
        IrExpr::If {
            cond,
            then_br,
            else_br,
        } => {
            walk_vars(cond, out, written);
            walk_vars(then_br, out, written);
            walk_vars(else_br, out, written);
        }
        IrExpr::ForLoop { iter, body, .. } => {
            walk_vars(iter, out, written);
            walk_vars(body, out, written);
        }
        IrExpr::Match { scrutinee, arms } => {
            walk_vars(scrutinee, out, written);
            for arm in arms {
                if let Some(g) = &arm.guard {
                    walk_vars(g, out, written);
                }
                walk_vars(&arm.body, out, written);
            }
        }
        IrExpr::Mock {
            handlers,
            shared,
            body,
            ..
        } => {
            written.extend(shared.iter().cloned());
            for (_, h) in handlers {
                walk_vars(h, out, written);
            }
            walk_vars(body, out, written);
        }
        _ => {}
    }
}

fn collect_lval_vars(lv: &IrLValue, out: &mut BTreeSet<String>) {
    match lv {
        IrLValue::Var(n) => {
            out.insert(n.clone());
        }
        IrLValue::Field { base, .. } => collect_lval_vars(base, out),
        IrLValue::Index { base, index } => {
            collect_lval_vars(base, out);
            collect_free_vars(index, out);
        }
    }
}

/// Whether `ty` names the type parameter `param`.
fn mentions_param(ty: &Ty, param: &str) -> bool {
    match ty {
        Ty::Param(name) => name == param,
        Ty::List(inner) | Ty::Option(inner) => mentions_param(inner, param),
        Ty::Map(key, value) | Ty::Result(key, value) => {
            mentions_param(key, param) || mentions_param(value, param)
        }
        Ty::Tuple(parts)
        | Ty::Struct { args: parts, .. }
        | Ty::Enum { args: parts, .. }
        | Ty::Interface { args: parts, .. } => parts.iter().any(|part| mentions_param(part, param)),
        _ => false,
    }
}

/// `ty` with each of `params` replaced by the type at its place in `args`.
fn substitute_params(ty: &Ty, params: &[String], args: &[Ty]) -> Ty {
    let go = |inner: &Ty| Box::new(substitute_params(inner, params, args));
    let all = |parts: &[Ty]| -> Vec<Ty> {
        parts
            .iter()
            .map(|part| substitute_params(part, params, args))
            .collect()
    };
    match ty {
        Ty::Param(name) => params
            .iter()
            .position(|param| param == name)
            .and_then(|index| args.get(index).cloned())
            .unwrap_or_else(|| ty.clone()),
        Ty::List(inner) => Ty::List(go(inner)),
        Ty::Option(inner) => Ty::Option(go(inner)),
        Ty::Map(key, value) => Ty::Map(go(key), go(value)),
        Ty::Result(ok, err) => Ty::Result(go(ok), go(err)),
        Ty::Tuple(parts) => Ty::Tuple(all(parts)),
        Ty::Struct { name, args: parts } => Ty::Struct {
            name: name.clone(),
            args: all(parts),
        },
        Ty::Enum { name, args: parts } => Ty::Enum {
            name: name.clone(),
            args: all(parts),
        },
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_decimal_money_math_never_drifts() {
        let a = Decimal::parse("0.10").unwrap();
        let b = Decimal::parse("0.20").unwrap();
        let sum = a.checked_add(b).unwrap();
        assert_eq!(sum, Decimal::parse("0.3").unwrap());
        assert_eq!(sum.to_string(), "0.30");

        let price = Decimal::parse("19.99").unwrap();
        let qty = Decimal::from_int(3);
        assert_eq!(price.checked_mul(qty).unwrap().to_string(), "59.97");
    }

    fn decimal(text: &str) -> Decimal {
        Decimal::parse(text).unwrap()
    }

    const HUGE: &str = "99999999999999999999999999999999999999";
    const TINY: &str = "0.00000000000000000000000000000000000001";

    #[test]
    fn sum_that_does_not_fit_at_the_finer_scale_is_none() {
        let sums = (
            decimal(HUGE).checked_add(decimal(TINY)),
            decimal(TINY).checked_sub(decimal(HUGE)),
        );

        assert_eq!(sums, (None, None));
    }

    #[test]
    fn comparison_never_overflows() {
        let (huge, tiny) = (decimal(HUGE), decimal(TINY));
        let negative_huge = huge.checked_neg().unwrap();

        assert_eq!(
            (
                huge.cmp(&tiny),
                tiny.cmp(&huge),
                negative_huge.cmp(&tiny),
                tiny.cmp(&negative_huge),
                Decimal::from_int(0).cmp(&tiny),
            ),
            (
                Ordering::Greater,
                Ordering::Less,
                Ordering::Less,
                Ordering::Greater,
                Ordering::Less,
            )
        );
    }

    #[test]
    fn product_keeps_a_scale_beyond_the_width_of_the_mantissa() {
        let product = decimal(TINY).checked_mul(decimal(TINY)).unwrap();

        assert_eq!(
            (product.mantissa, product.scale, product.to_string().len()),
            (1, 76, 78)
        );
    }

    #[test]
    fn product_whose_scale_does_not_fit_is_none() {
        let small = Decimal {
            mantissa: 1,
            scale: 200,
        };

        assert_eq!(small.checked_mul(small), None);
    }

    #[test]
    fn quotient_that_does_not_fit_is_none_and_not_a_panic() {
        let lowest = Decimal {
            mantissa: i128::MIN,
            scale: 0,
        };

        assert_eq!(
            (
                decimal(TINY).checked_div(decimal(HUGE)),
                lowest.checked_div(Decimal::from_int(-1)),
                lowest.checked_neg(),
            ),
            (None, None, None)
        );
    }

    #[test]
    fn small_fraction_is_printed_with_its_leading_zeros() {
        let printed: Vec<String> = ["0.05", "-0.05", "-12.50", "7", "0.000"]
            .into_iter()
            .map(|text| decimal(text).to_string())
            .collect();

        assert_eq!(printed, ["0.05", "-0.05", "-12.50", "7", "0.000"]);
    }
}

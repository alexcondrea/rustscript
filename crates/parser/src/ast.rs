//! Span-annotated Abstract Syntax Tree (AST) for RustScript v0.1.

use rsc_diagnostics::Span;

#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    pub items: Vec<Item>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Use(UseDecl),
    Struct(StructDecl),
    Enum(EnumDecl),
    Interface(InterfaceDecl),
    Impl(ImplDecl),
    Capability(CapabilityDecl),
    Const(ConstDecl),
    Fn(FnDecl),
    /// A function without a body: what the contract of a native leaf declares
    /// for a function that the leaf's library implements.
    FnSig(FnSig),
    Test(TestDecl),
}

/// `const MAX: Int = 10`: a named value known when the program is compiled.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstDecl {
    pub is_pub: bool,
    pub name: String,
    pub ty: TypeExpr,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UseDecl {
    pub path: Vec<String>,
    pub symbols: Vec<String>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructDecl {
    pub is_pub: bool,
    pub name: String,
    pub type_params: Vec<String>,
    pub fields: Vec<FieldDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldDecl {
    pub is_pub: bool,
    pub name: String,
    pub ty: TypeExpr,
    pub default: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnumDecl {
    pub is_pub: bool,
    pub name: String,
    pub type_params: Vec<String>,
    pub variants: Vec<VariantDecl>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VariantDecl {
    pub name: String,
    pub kind: VariantKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum VariantKind {
    Unit,
    Tuple(Vec<TypeExpr>),
    Struct(Vec<FieldDecl>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct InterfaceDecl {
    pub is_pub: bool,
    pub name: String,
    pub type_params: Vec<String>,
    pub methods: Vec<FnSig>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImplDecl {
    pub type_params: Vec<String>,
    /// The bounds written in the type parameters (`impl<T: Ordered> ...`).
    pub bounds: Vec<TypeBound>,
    pub interface: Option<String>,
    pub interface_type_args: Vec<TypeExpr>,
    pub target: String,
    /// The type arguments written after the target of an `impl` of a
    /// built-in generic type (`impl List<String>`, `impl<V> Map<String, V>`);
    /// empty when the type parameters stand for them (`impl<T> List`).
    pub target_args: Vec<TypeExpr>,
    pub methods: Vec<FnDecl>,
    /// Methods declared without a body: what a native standard module adds
    /// to a built-in type (`pub fn sum(self) -> T`).
    pub native: Vec<FnSig>,
    /// The module whose files declare this `impl`, as a file writes it in a
    /// `use` line (`std/text`, `billing`); empty until a pass fills it in.
    pub module: String,
    pub span: Span,
}

/// What a generic parameter must support: `Ordered` implies `Equatable`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bound {
    Equatable,
    Ordered,
}

impl Bound {
    pub fn name(self) -> &'static str {
        match self {
            Bound::Equatable => "Equatable",
            Bound::Ordered => "Ordered",
        }
    }
}

/// `T: Ordered` in the type parameters of a function or an `impl`.
#[derive(Debug, Clone, PartialEq)]
pub struct TypeBound {
    pub param: String,
    pub bound: Bound,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CapabilityDecl {
    pub is_pub: bool,
    pub name: String,
    pub methods: Vec<FnSig>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Receiver {
    None,
    SelfVal,
    MutSelf,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: TypeExpr,
    pub default: Option<Expr>,
    pub span: Span,
}

/// `requires <condition> else "<message>"` after a signature: what the
/// arguments of a call must satisfy.
#[derive(Debug, Clone, PartialEq)]
pub struct Requirement {
    pub condition: Expr,
    /// The condition as it is written in the source.
    pub text: String,
    pub message: String,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FnSig {
    pub is_pub: bool,
    pub name: String,
    pub type_params: Vec<String>,
    /// The bounds written in the type parameters (`<T: Ordered>`).
    pub bounds: Vec<TypeBound>,
    pub receiver: Receiver,
    pub params: Vec<Param>,
    pub return_type: Option<TypeExpr>,
    pub capabilities: Vec<String>,
    pub requires: Vec<Requirement>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FnDecl {
    pub sig: FnSig,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TestDecl {
    pub name: String,
    pub body: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeExpr {
    Unit(Span),
    Named {
        name: String,
        args: Vec<TypeExpr>,
        span: Span,
    },
    Optional(Box<TypeExpr>, Span),
    Tuple(Vec<TypeExpr>, Span),
    Fn {
        params: Vec<TypeExpr>,
        ret: Box<TypeExpr>,
        capabilities: Vec<String>,
        span: Span,
    },
}

impl TypeExpr {
    pub fn span(&self) -> Span {
        match self {
            TypeExpr::Unit(s)
            | TypeExpr::Named { span: s, .. }
            | TypeExpr::Optional(_, s)
            | TypeExpr::Tuple(_, s)
            | TypeExpr::Fn { span: s, .. } => *s,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub stmts: Vec<Stmt>,
    pub tail: Option<Box<Expr>>,
    pub span: Span,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    AddAssign,
    SubAssign,
    MulAssign,
    DivAssign,
    BitAndAssign,
    BitOrAssign,
    BitXorAssign,
    ShlAssign,
    ShrAssign,
}

impl AssignOp {
    /// The operator a compound assignment applies: `x <<= n` is `x = x << n`.
    pub fn operator(self) -> Option<BinOp> {
        Some(match self {
            AssignOp::Assign => return None,
            AssignOp::AddAssign => BinOp::Add,
            AssignOp::SubAssign => BinOp::Sub,
            AssignOp::MulAssign => BinOp::Mul,
            AssignOp::DivAssign => BinOp::Div,
            AssignOp::BitAndAssign => BinOp::BitAnd,
            AssignOp::BitOrAssign => BinOp::BitOr,
            AssignOp::BitXorAssign => BinOp::BitXor,
            AssignOp::ShlAssign => BinOp::Shl,
            AssignOp::ShrAssign => BinOp::Shr,
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Let {
        pattern: Pattern,
        ty: Option<TypeExpr>,
        value: Expr,
        else_block: Option<Block>,
        span: Span,
    },
    Var {
        name: String,
        ty: Option<TypeExpr>,
        value: Expr,
        span: Span,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
        span: Span,
    },
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum InterpPart {
    Literal(String),
    Expr(Expr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Neg,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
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
    NullCoalesce,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
}

impl BinOp {
    /// `&`, `|`, `^`, `<<` and `>>`: the operators on the bits of an `Int`.
    pub fn is_bitwise(self) -> bool {
        matches!(
            self,
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr
        )
    }

    /// The operator as it is written.
    pub fn symbol(self) -> &'static str {
        match self {
            BinOp::Add => "+",
            BinOp::Sub => "-",
            BinOp::Mul => "*",
            BinOp::Div => "/",
            BinOp::Rem => "%",
            BinOp::Eq => "==",
            BinOp::NotEq => "!=",
            BinOp::Lt => "<",
            BinOp::LtEq => "<=",
            BinOp::Gt => ">",
            BinOp::GtEq => ">=",
            BinOp::And => "&&",
            BinOp::Or => "||",
            BinOp::NullCoalesce => "??",
            BinOp::BitAnd => "&",
            BinOp::BitOr => "|",
            BinOp::BitXor => "^",
            BinOp::Shl => "<<",
            BinOp::Shr => ">>",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallArg {
    pub label: Option<String>,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StructInitField {
    pub name: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClosureParam {
    pub name: String,
    pub ty: Option<TypeExpr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub guard: Option<Expr>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MockArm {
    pub method: String,
    pub params: Vec<String>,
    pub body: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HtmlAttr {
    pub name: String,
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HtmlChild {
    Text(String, Span),
    Element(HtmlElement),
    Expr(Expr),
}

#[derive(Debug, Clone, PartialEq)]
pub struct HtmlElement {
    pub tag: String,
    pub attrs: Vec<HtmlAttr>,
    pub children: Vec<HtmlChild>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Unit(Span),
    Int(i64, Span),
    Float(f64, Span),
    Decimal(String, Span),
    Bool(bool, Span),
    String(String, Span),
    Interpolated(Vec<InterpPart>, Span),
    SelfVal(Span),
    Ident(String, Span),
    Path(Vec<String>, Span),
    Tuple(Vec<Expr>, Span),
    List(Vec<Expr>, Span),
    Map(Vec<(Expr, Expr)>, Span),
    StructLit {
        path: Vec<String>,
        type_args: Vec<TypeExpr>,
        spread: Option<Box<Expr>>,
        fields: Vec<StructInitField>,
        span: Span,
    },
    Unary {
        op: UnaryOp,
        expr: Box<Expr>,
        span: Span,
    },
    Binary {
        op: BinOp,
        lhs: Box<Expr>,
        rhs: Box<Expr>,
        span: Span,
    },
    /// `start..end`: the `Int`s from `start` up to, not including, `end`.
    Range {
        start: Box<Expr>,
        end: Box<Expr>,
        span: Span,
    },
    Field {
        base: Box<Expr>,
        field: String,
        optional: bool,
        span: Span,
    },
    Index {
        base: Box<Expr>,
        index: Box<Expr>,
        span: Span,
    },
    Call {
        callee: Box<Expr>,
        type_args: Vec<TypeExpr>,
        args: Vec<CallArg>,
        span: Span,
    },
    MethodCall {
        receiver: Box<Expr>,
        method: String,
        optional: bool,
        type_args: Vec<TypeExpr>,
        args: Vec<CallArg>,
        span: Span,
    },
    Try(Box<Expr>, Span),
    Block(Block),
    If {
        cond: Box<Expr>,
        then_branch: Block,
        else_branch: Option<Box<Expr>>,
        span: Span,
    },
    For {
        binding: Pattern,
        iter: Box<Expr>,
        body: Block,
        span: Span,
    },
    Match {
        scrutinee: Box<Expr>,
        arms: Vec<MatchArm>,
        span: Span,
    },
    Closure {
        params: Vec<ClosureParam>,
        return_type: Option<TypeExpr>,
        capabilities: Vec<String>,
        body: Block,
        span: Span,
    },
    Mock {
        capability: String,
        arms: Vec<MockArm>,
        body: Block,
        span: Span,
    },
    Html(HtmlElement),
    Return(Option<Box<Expr>>, Span),
    Break(Span),
    Continue(Span),
}

impl Expr {
    pub fn span(&self) -> Span {
        match self {
            Expr::Unit(s)
            | Expr::Int(_, s)
            | Expr::Float(_, s)
            | Expr::Decimal(_, s)
            | Expr::Bool(_, s)
            | Expr::String(_, s)
            | Expr::Interpolated(_, s)
            | Expr::SelfVal(s)
            | Expr::Ident(_, s)
            | Expr::Path(_, s)
            | Expr::Tuple(_, s)
            | Expr::List(_, s)
            | Expr::Map(_, s)
            | Expr::StructLit { span: s, .. }
            | Expr::Unary { span: s, .. }
            | Expr::Binary { span: s, .. }
            | Expr::Range { span: s, .. }
            | Expr::Field { span: s, .. }
            | Expr::Index { span: s, .. }
            | Expr::Call { span: s, .. }
            | Expr::MethodCall { span: s, .. }
            | Expr::Try(_, s)
            | Expr::If { span: s, .. }
            | Expr::For { span: s, .. }
            | Expr::Match { span: s, .. }
            | Expr::Closure { span: s, .. }
            | Expr::Mock { span: s, .. }
            | Expr::Return(_, s)
            | Expr::Break(s)
            | Expr::Continue(s) => *s,
            Expr::Block(b) => b.span,
            Expr::Html(h) => h.span,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldPattern {
    pub name: String,
    pub pattern: Option<Pattern>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pattern {
    Wildcard(Span),
    Ident(String, Span),
    Literal(Box<Expr>),
    Tuple(Vec<Pattern>, Span),
    List {
        elements: Vec<Pattern>,
        has_rest: bool,
        span: Span,
    },
    Variant {
        path: Vec<String>,
        kind: VariantPatternKind,
        span: Span,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum VariantPatternKind {
    Unit,
    Tuple(Vec<Pattern>),
    Struct { fields: Vec<FieldPattern> },
}

impl Pattern {
    pub fn span(&self) -> Span {
        match self {
            Pattern::Wildcard(s)
            | Pattern::Ident(_, s)
            | Pattern::Tuple(_, s)
            | Pattern::List { span: s, .. }
            | Pattern::Variant { span: s, .. } => *s,
            Pattern::Literal(e) => e.span(),
        }
    }
}

//! The `requires` lines of a signature: what a condition may be made of, and
//! the constant evaluation of a condition at a call whose arguments are
//! constants.

use std::collections::HashMap;

use rsc_diagnostics::Span;
use rsc_parser::ast::{BinOp, Expr, UnaryOp};

/// What a condition is made of, for the help of an error.
pub(crate) const CONDITION_HELP: &str = "a condition reads the parameters with literals, `==` `!=` `<` `<=` `>` `>=` `&&` `||` `!` `+` `-` `*` `/` `%`, fields and `len()`";

/// A value a condition can be evaluated on at compile time.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Const {
    Int(i64),
    Float(f64),
    Bool(bool),
    Text(String),
    List(Vec<Const>),
    Map(Vec<(Const, Const)>),
    Struct(Vec<(String, Const)>),
}

/// The value of an argument that is a constant expression: a literal, a
/// negative number literal, or a list, map or struct literal of constants.
pub(crate) fn constant_of(expr: &Expr) -> Option<Const> {
    match expr {
        Expr::Int(value, _) => Some(Const::Int(*value)),
        Expr::Float(value, _) => Some(Const::Float(*value)),
        Expr::Bool(value, _) => Some(Const::Bool(*value)),
        Expr::String(value, _) => Some(Const::Text(value.clone())),
        Expr::Unary {
            op: UnaryOp::Neg,
            expr,
            ..
        } => match constant_of(expr)? {
            Const::Int(value) => value.checked_neg().map(Const::Int),
            Const::Float(value) => Some(Const::Float(-value)),
            _ => None,
        },
        Expr::List(items, _) => items
            .iter()
            .map(constant_of)
            .collect::<Option<Vec<_>>>()
            .map(Const::List),
        Expr::Map(pairs, _) => pairs
            .iter()
            .map(|(key, value)| Some((constant_of(key)?, constant_of(value)?)))
            .collect::<Option<Vec<_>>>()
            .map(Const::Map),
        Expr::StructLit {
            spread: None,
            fields,
            ..
        } => fields
            .iter()
            .map(|field| Some((field.name.clone(), constant_of(&field.value)?)))
            .collect::<Option<Vec<_>>>()
            .map(Const::Struct),
        _ => None,
    }
}

/// The value of an expression that is a constant where `lookup` knows the
/// names it reads: what `constant_of` accepts, a name that `lookup` gives a
/// value for, and the operators, fields and `len()` of a condition on such
/// values.
pub(crate) fn constant_with(expr: &Expr, lookup: &dyn Fn(&str) -> Option<Const>) -> Option<Const> {
    match expr {
        Expr::Ident(name, _) => lookup(name),
        Expr::List(items, _) => items
            .iter()
            .map(|item| constant_with(item, lookup))
            .collect::<Option<Vec<_>>>()
            .map(Const::List),
        Expr::Map(pairs, _) => pairs
            .iter()
            .map(|(key, value)| Some((constant_with(key, lookup)?, constant_with(value, lookup)?)))
            .collect::<Option<Vec<_>>>()
            .map(Const::Map),
        Expr::StructLit {
            spread: None,
            fields,
            ..
        } => fields
            .iter()
            .map(|field| Some((field.name.clone(), constant_with(&field.value, lookup)?)))
            .collect::<Option<Vec<_>>>()
            .map(Const::Struct),
        Expr::Unary { .. } | Expr::Binary { .. } | Expr::Field { .. } | Expr::MethodCall { .. } => {
            let mut read = Vec::new();
            parameters_read(expr, &mut read);
            let bound: Option<HashMap<String, Const>> = read
                .into_iter()
                .map(|name| {
                    let value = lookup(&name)?;
                    Some((name, value))
                })
                .collect();
            evaluate(expr, &bound?)
        }
        other => constant_of(other),
    }
}

/// The parameters a condition reads, `self` included.
pub(crate) fn parameters_read(expr: &Expr, found: &mut Vec<String>) {
    match expr {
        Expr::SelfVal(_) => found.push("self".to_string()),
        Expr::Ident(name, _) => found.push(name.clone()),
        Expr::Unary { expr, .. } => parameters_read(expr, found),
        Expr::Binary { lhs, rhs, .. } => {
            parameters_read(lhs, found);
            parameters_read(rhs, found);
        }
        Expr::Field { base, .. } => parameters_read(base, found),
        Expr::MethodCall { receiver, .. } => parameters_read(receiver, found),
        _ => {}
    }
}

/// The value of a condition, when every parameter it reads is bound and the
/// operations are defined for the values.
pub(crate) fn evaluate(expr: &Expr, bound: &HashMap<String, Const>) -> Option<Const> {
    match expr {
        Expr::SelfVal(_) => bound.get("self").cloned(),
        Expr::Ident(name, _) => bound.get(name).cloned(),
        Expr::Int(..) | Expr::Float(..) | Expr::Bool(..) | Expr::String(..) => constant_of(expr),
        Expr::Unary {
            op: UnaryOp::Not,
            expr,
            ..
        } => match evaluate(expr, bound)? {
            Const::Bool(value) => Some(Const::Bool(!value)),
            _ => None,
        },
        Expr::Unary {
            op: UnaryOp::Neg,
            expr,
            ..
        } => match evaluate(expr, bound)? {
            Const::Int(value) => value.checked_neg().map(Const::Int),
            Const::Float(value) => Some(Const::Float(-value)),
            _ => None,
        },
        Expr::Binary { op, lhs, rhs, .. } => evaluate_binary(*op, lhs, rhs, bound),
        Expr::Field {
            base,
            field,
            optional: false,
            ..
        } => match evaluate(base, bound)? {
            Const::Struct(fields) => fields
                .into_iter()
                .find(|(name, _)| name == field)
                .map(|(_, value)| value),
            _ => None,
        },
        Expr::MethodCall {
            receiver,
            method,
            optional: false,
            args,
            ..
        } if method == "len" && args.is_empty() => {
            let length = match evaluate(receiver, bound)? {
                Const::Text(text) => text.chars().count(),
                Const::List(items) => items.len(),
                Const::Map(pairs) => pairs.len(),
                _ => return None,
            };
            i64::try_from(length).ok().map(Const::Int)
        }
        _ => None,
    }
}

fn evaluate_binary(
    op: BinOp,
    lhs: &Expr,
    rhs: &Expr,
    bound: &HashMap<String, Const>,
) -> Option<Const> {
    let left = evaluate(lhs, bound)?;
    match (op, &left) {
        (BinOp::And, Const::Bool(false)) => return Some(Const::Bool(false)),
        (BinOp::Or, Const::Bool(true)) => return Some(Const::Bool(true)),
        _ => {}
    }
    let right = evaluate(rhs, bound)?;
    match (op, left, right) {
        (BinOp::And | BinOp::Or, Const::Bool(_), Const::Bool(value)) => Some(Const::Bool(value)),
        (BinOp::Eq, left, right) => Some(Const::Bool(left == right)),
        (BinOp::NotEq, left, right) => Some(Const::Bool(left != right)),
        (BinOp::Lt | BinOp::LtEq | BinOp::Gt | BinOp::GtEq, left, right) => {
            let ordering = match (&left, &right) {
                (Const::Int(left), Const::Int(right)) => left.partial_cmp(right),
                (Const::Float(left), Const::Float(right)) => left.partial_cmp(right),
                (Const::Text(left), Const::Text(right)) => left.partial_cmp(right),
                _ => None,
            }?;
            Some(Const::Bool(match op {
                BinOp::Lt => ordering.is_lt(),
                BinOp::LtEq => ordering.is_le(),
                BinOp::Gt => ordering.is_gt(),
                _ => ordering.is_ge(),
            }))
        }
        (BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem, left, right) => {
            match (left, right) {
                (Const::Int(left), Const::Int(right)) => match op {
                    BinOp::Add => left.checked_add(right),
                    BinOp::Sub => left.checked_sub(right),
                    BinOp::Mul => left.checked_mul(right),
                    BinOp::Div => left.checked_div(right),
                    _ => left.checked_rem(right),
                }
                .map(Const::Int),
                (Const::Float(left), Const::Float(right)) => Some(Const::Float(match op {
                    BinOp::Add => left + right,
                    BinOp::Sub => left - right,
                    BinOp::Mul => left * right,
                    BinOp::Div => left / right,
                    _ => left % right,
                })),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Why an expression is not allowed in a condition, and where.
pub(crate) struct NotAllowed {
    pub message: String,
    pub span: Span,
}

/// The first part of `expr` that a condition may not contain: anything but
/// the parameters, literals, the operators, fields and the method `len`.
pub(crate) fn not_allowed(
    expr: &Expr,
    parameters: &[String],
    function: &str,
) -> Option<NotAllowed> {
    let refuse = |message: String, span: Span| Some(NotAllowed { message, span });
    match expr {
        Expr::Int(..) | Expr::Float(..) | Expr::Decimal(..) | Expr::Bool(..) | Expr::String(..) => {
            None
        }
        Expr::SelfVal(span) => {
            if parameters.iter().any(|name| name == "self") {
                None
            } else {
                refuse(
                    format!(
                        "a `requires` condition can read only the parameters of `{function}`: `self` is not one"
                    ),
                    *span,
                )
            }
        }
        Expr::Ident(name, span) => {
            if parameters.contains(name) {
                None
            } else {
                refuse(
                    format!(
                        "a `requires` condition can read only the parameters of `{function}`: `{name}` is not one"
                    ),
                    *span,
                )
            }
        }
        Expr::Unary { expr, .. } => not_allowed(expr, parameters, function),
        Expr::Binary {
            op: BinOp::NullCoalesce,
            span,
            ..
        } => refuse("a `requires` condition cannot use `??`".to_string(), *span),
        Expr::Binary { lhs, rhs, .. } => not_allowed(lhs, parameters, function)
            .or_else(|| not_allowed(rhs, parameters, function)),
        Expr::Field {
            base,
            optional,
            span,
            ..
        } => {
            if *optional {
                refuse("a `requires` condition cannot use `?.`".to_string(), *span)
            } else {
                not_allowed(base, parameters, function)
            }
        }
        Expr::MethodCall {
            receiver,
            method,
            optional,
            args,
            span,
            ..
        } => {
            if method == "len" && args.is_empty() && !optional {
                not_allowed(receiver, parameters, function)
            } else {
                let callee = match &**receiver {
                    Expr::Ident(name, _) => format!("{name}.{method}"),
                    _ => format!(".{method}"),
                };
                refuse(
                    format!("a `requires` condition cannot call `{callee}`"),
                    *span,
                )
            }
        }
        Expr::Call { callee, span, .. } => {
            if matches!(**callee, Expr::Closure { .. }) {
                return refuse(
                    "a `requires` condition cannot contain a closure".to_string(),
                    *span,
                );
            }
            let name = match &**callee {
                Expr::Ident(name, _) => name.clone(),
                Expr::Path(segments, _) => segments.join("::"),
                _ => "a value".to_string(),
            };
            refuse(
                format!("a `requires` condition cannot call `{name}`"),
                *span,
            )
        }
        Expr::Closure { span, .. } => refuse(
            "a `requires` condition cannot contain a closure".to_string(),
            *span,
        ),
        other => refuse(
            "a `requires` condition is built from parameters, literals and operators only"
                .to_string(),
            other.span(),
        ),
    }
}

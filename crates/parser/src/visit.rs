//! A walk over every expression of an item, for passes that rewrite calls
//! and need no scopes.

use crate::ast::{
    Block, CallArg, Expr, FieldDecl, FnSig, HtmlChild, HtmlElement, InterpPart, Item, Pattern,
    Stmt, VariantKind, VariantPatternKind,
};

/// Calls `visit` on every expression of `item`, an expression before its
/// parts. What `visit` puts in the place of an expression is walked instead
/// of what was there.
pub fn for_each_expr_mut(item: &mut Item, visit: &mut dyn FnMut(&mut Expr)) {
    match item {
        Item::Use(_) => {}
        Item::Struct(decl) => fields(&mut decl.fields, visit),
        Item::Enum(decl) => {
            for variant in &mut decl.variants {
                if let VariantKind::Struct(variant_fields) = &mut variant.kind {
                    fields(variant_fields, visit);
                }
            }
        }
        Item::Interface(decl) => signatures(&mut decl.methods, visit),
        Item::Capability(decl) => signatures(&mut decl.methods, visit),
        Item::Impl(decl) => {
            signatures(&mut decl.native, visit);
            for method in &mut decl.methods {
                signature(&mut method.sig, visit);
                block(&mut method.body, visit);
            }
        }
        Item::Fn(decl) => {
            signature(&mut decl.sig, visit);
            block(&mut decl.body, visit);
        }
        Item::FnSig(sig) => signature(sig, visit),
        Item::Const(decl) => expr(&mut decl.value, visit),
        Item::Test(decl) => block(&mut decl.body, visit),
    }
}

/// The names that `node` reads, each as often as it is read.
pub fn identifiers(node: &Expr) -> Vec<String> {
    let mut copy = node.clone();
    let mut found = Vec::new();
    expr(&mut copy, &mut |part| {
        if let Expr::Ident(read, _) = part {
            found.push(read.clone());
        }
    });
    found
}

/// Every expression inside `node`, `node` itself included.
pub fn each_subexpr(node: &Expr, visit: &mut dyn FnMut(&Expr)) {
    let mut copy = node.clone();
    expr(&mut copy, &mut |part| visit(part));
}

/// Whether `name` is read anywhere in `node`.
pub fn mentions(node: &Expr, name: &str) -> bool {
    let mut copy = node.clone();
    let mut found = false;
    expr(&mut copy, &mut |part| {
        if matches!(part, Expr::Ident(read, _) if read == name) {
            found = true;
        }
    });
    found
}

fn fields(fields: &mut [FieldDecl], visit: &mut dyn FnMut(&mut Expr)) {
    for field in fields {
        if let Some(default) = &mut field.default {
            expr(default, visit);
        }
    }
}

fn signatures(signatures: &mut [FnSig], visit: &mut dyn FnMut(&mut Expr)) {
    for sig in signatures {
        signature(sig, visit);
    }
}

fn signature(sig: &mut FnSig, visit: &mut dyn FnMut(&mut Expr)) {
    for param in &mut sig.params {
        if let Some(default) = &mut param.default {
            expr(default, visit);
        }
    }
    for requirement in &mut sig.requires {
        expr(&mut requirement.condition, visit);
    }
}

fn block(block: &mut Block, visit: &mut dyn FnMut(&mut Expr)) {
    for stmt in &mut block.stmts {
        match stmt {
            Stmt::Let {
                pattern: binding,
                value,
                else_block,
                ..
            } => {
                pattern(binding, visit);
                expr(value, visit);
                if let Some(else_block) = else_block {
                    self::block(else_block, visit);
                }
            }
            Stmt::Var { value, .. } => expr(value, visit),
            Stmt::Assign { target, value, .. } => {
                expr(target, visit);
                expr(value, visit);
            }
            Stmt::Expr(value) => expr(value, visit),
        }
    }
    if let Some(tail) = &mut block.tail {
        expr(tail, visit);
    }
}

fn pattern(pattern: &mut Pattern, visit: &mut dyn FnMut(&mut Expr)) {
    match pattern {
        Pattern::Wildcard(_) | Pattern::Ident(_, _) => {}
        Pattern::Literal(literal) => expr(literal, visit),
        Pattern::Tuple(parts, _)
        | Pattern::List {
            elements: parts, ..
        } => {
            for part in parts {
                self::pattern(part, visit);
            }
        }
        Pattern::Variant { kind, .. } => match kind {
            VariantPatternKind::Unit => {}
            VariantPatternKind::Tuple(parts) => {
                for part in parts {
                    self::pattern(part, visit);
                }
            }
            VariantPatternKind::Struct { fields, .. } => {
                for field in fields {
                    if let Some(field_pattern) = &mut field.pattern {
                        self::pattern(field_pattern, visit);
                    }
                }
            }
        },
    }
}

fn args(args: &mut [CallArg], visit: &mut dyn FnMut(&mut Expr)) {
    for arg in args {
        expr(&mut arg.value, visit);
    }
}

fn html(element: &mut HtmlElement, visit: &mut dyn FnMut(&mut Expr)) {
    for attr in &mut element.attrs {
        expr(&mut attr.value, visit);
    }
    for child in &mut element.children {
        match child {
            HtmlChild::Text(_, _) => {}
            HtmlChild::Element(child) => html(child, visit),
            HtmlChild::Expr(value) => expr(value, visit),
        }
    }
}

fn expr(node: &mut Expr, visit: &mut dyn FnMut(&mut Expr)) {
    visit(node);
    match node {
        Expr::Unit(_)
        | Expr::Int(_, _)
        | Expr::Float(_, _)
        | Expr::Decimal(_, _)
        | Expr::Bool(_, _)
        | Expr::String(_, _)
        | Expr::SelfVal(_)
        | Expr::Ident(_, _)
        | Expr::Path(_, _)
        | Expr::Break(_)
        | Expr::Continue(_) => {}
        Expr::Interpolated(parts, _) => {
            for part in parts {
                if let InterpPart::Expr(value) = part {
                    expr(value, visit);
                }
            }
        }
        Expr::Tuple(items, _) | Expr::List(items, _) => {
            for item in items {
                expr(item, visit);
            }
        }
        Expr::Map(entries, _) => {
            for (key, value) in entries {
                expr(key, visit);
                expr(value, visit);
            }
        }
        Expr::StructLit { spread, fields, .. } => {
            if let Some(spread) = spread {
                expr(spread, visit);
            }
            for field in fields {
                expr(&mut field.value, visit);
            }
        }
        Expr::Unary { expr: inner, .. } | Expr::Try(inner, _) => expr(inner, visit),
        Expr::Binary { lhs, rhs, .. } => {
            expr(lhs, visit);
            expr(rhs, visit);
        }
        Expr::Range { start, end, .. } => {
            expr(start, visit);
            expr(end, visit);
        }
        Expr::Field { base, .. } => expr(base, visit),
        Expr::Index { base, index, .. } => {
            expr(base, visit);
            expr(index, visit);
        }
        Expr::Call {
            callee,
            args: call_args,
            ..
        } => {
            expr(callee, visit);
            args(call_args, visit);
        }
        Expr::MethodCall {
            receiver,
            args: call_args,
            ..
        } => {
            expr(receiver, visit);
            args(call_args, visit);
        }
        Expr::Block(inner) => block(inner, visit),
        Expr::If {
            cond,
            then_branch,
            else_branch,
            ..
        } => {
            expr(cond, visit);
            block(then_branch, visit);
            if let Some(else_branch) = else_branch {
                expr(else_branch, visit);
            }
        }
        Expr::For {
            binding,
            iter,
            body,
            ..
        } => {
            pattern(binding, visit);
            expr(iter, visit);
            block(body, visit);
        }
        Expr::Match {
            scrutinee, arms, ..
        } => {
            expr(scrutinee, visit);
            for arm in arms {
                pattern(&mut arm.pattern, visit);
                if let Some(guard) = &mut arm.guard {
                    expr(guard, visit);
                }
                expr(&mut arm.body, visit);
            }
        }
        Expr::Closure { body, .. } => block(body, visit),
        Expr::Mock { arms, body, .. } => {
            for arm in arms {
                expr(&mut arm.body, visit);
            }
            block(body, visit);
        }
        Expr::Html(element) => html(element, visit),
        Expr::Return(value, _) => {
            if let Some(value) = value {
                expr(value, visit);
            }
        }
    }
}

/// Calls `visit` on every expression of `body` (read only), an expression
/// before its parts.
pub fn for_each_expr_in_block(body: &Block, visit: &mut dyn FnMut(&Expr)) {
    let mut copy = body.clone();
    block(&mut copy, &mut |part| visit(part));
}

/// Calls `visit` on every statement of `body`, also those of the blocks inside it.
pub fn for_each_stmt_in_block(body: &Block, visit: &mut dyn FnMut(&Stmt)) {
    for stmt in &body.stmts {
        visit(stmt);
    }
    for_each_expr_in_block(body, &mut |part| {
        let inner: Option<&Block> = match part {
            Expr::Block(inner) => Some(inner),
            Expr::If { then_branch, .. } => Some(then_branch),
            Expr::For { body, .. } | Expr::Closure { body, .. } | Expr::Mock { body, .. } => {
                Some(body)
            }
            _ => None,
        };
        if let Some(inner) = inner {
            for stmt in &inner.stmts {
                visit(stmt);
            }
        }
    });
}

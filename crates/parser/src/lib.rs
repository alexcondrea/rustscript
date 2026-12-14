//! Recursive-descent + Pratt expression parser for RustScript (`.rsx`).

pub mod ast;
pub mod rust_names;
pub mod visit;

pub use ast::*;
use rsc_diagnostics::{Diagnostic, Span};
use rsc_lexer::{Token, TokenKind, tokenize};

pub fn parse_source(file_id: u32, src: &str) -> (Module, Vec<Diagnostic>) {
    let (tokens, mut diags) = tokenize(file_id, src);
    let (module, parse_diags) = parse_tokens_in(file_id, &tokens, src);
    diags.extend(parse_diags);
    (module, diags)
}

pub fn parse_tokens(file_id: u32, tokens: &[Token]) -> (Module, Vec<Diagnostic>) {
    parse_tokens_in(file_id, tokens, "")
}

fn parse_tokens_in(file_id: u32, tokens: &[Token], source: &str) -> (Module, Vec<Diagnostic>) {
    let mut parser = Parser {
        file_id,
        tokens,
        source,
        pos: 0,
        last_effects_start: 0,
        allow_struct_lit: true,
        accepted_since_error: QUIET_TOKENS_AFTER_ERROR,
        diagnostics: Vec::new(),
    };
    let module = parser.parse_module();
    let mut diagnostics = parser.diagnostics;
    diagnostics.extend(commas_before_a_closing_bracket(tokens));
    diagnostics.sort_by_key(|diagnostic| diagnostic.span.start);
    (module, diagnostics)
}

/// `[1, 2,]`, `add(a, b,)`, `{"a": 1,}`: a comma directly before the closing
/// bracket on the same line. A list that is broken over several lines ends
/// its last line with a comma, which is the form `rsc fmt` writes.
fn commas_before_a_closing_bracket(tokens: &[Token]) -> Vec<Diagnostic> {
    tokens
        .windows(2)
        .enumerate()
        .filter(|(_, pair)| pair[0].kind == TokenKind::Comma && !pair[1].had_newline)
        .filter(|(comma, _)| !ends_a_tuple_of_one(tokens, *comma))
        .filter_map(|(_, pair)| {
            let (closing, example) = match pair[1].kind {
                TokenKind::RParen => (")", "(first, second)"),
                TokenKind::RBracket => ("]", "[first, second]"),
                TokenKind::RBrace => ("}", "{ first, second }"),
                _ => return None,
            };
            Some(
                Diagnostic::error(
                    "spelling",
                    format!("a `,` directly before `{closing}` is not used"),
                    pair[0].span,
                )
                .with_help(format!("remove the `,`: `{example}`")),
            )
        })
        .collect()
}

/// Whether the comma at `comma` is the one that makes `(value,)` a tuple of
/// one element: it is the only comma of its parentheses, and they are not
/// the arguments of a call.
fn ends_a_tuple_of_one(tokens: &[Token], comma: usize) -> bool {
    if tokens.get(comma + 1).map(|token| &token.kind) != Some(&TokenKind::RParen) {
        return false;
    }
    let mut depth = 0usize;
    for index in (0..comma).rev() {
        match tokens[index].kind {
            TokenKind::RParen | TokenKind::RBracket | TokenKind::RBrace => depth += 1,
            TokenKind::LBracket | TokenKind::LBrace if depth > 0 => depth -= 1,
            TokenKind::LParen if depth > 0 => depth -= 1,
            TokenKind::LParen => {
                let after_a_callee = index > 0
                    && matches!(
                        tokens[index - 1].kind,
                        TokenKind::Ident(_)
                            | TokenKind::RParen
                            | TokenKind::RBracket
                            | TokenKind::Gt
                            | TokenKind::Fn
                    );
                return !after_a_callee;
            }
            TokenKind::Comma if depth == 0 => return false,
            TokenKind::LBracket | TokenKind::LBrace => return false,
            _ => {}
        }
    }
    false
}

/// A type as it is written, for a help that shows the author's own type.
pub fn type_text(ty: &TypeExpr) -> Option<String> {
    match ty {
        TypeExpr::Unit(_) => Some("()".to_string()),
        TypeExpr::Named { name, args, .. } if args.is_empty() => Some(name.clone()),
        TypeExpr::Named { name, args, .. } => {
            let args: Option<Vec<String>> = args.iter().map(type_text).collect();
            Some(format!("{name}<{}>", args?.join(", ")))
        }
        TypeExpr::Optional(inner, _) => Some(format!("{}?", type_text(inner)?)),
        TypeExpr::Tuple(parts, _) => {
            let parts: Option<Vec<String>> = parts.iter().map(type_text).collect();
            Some(format!("({})", parts?.join(", ")))
        }
        TypeExpr::Fn { .. } => None,
    }
}

const QUIET_TOKENS_AFTER_ERROR: usize = 3;

const BUILT_IN_TYPE_NAMES: [&str; 14] = [
    "Int", "Float", "Decimal", "BigInt", "Bool", "String", "Bytes", "DateTime", "Date", "Duration",
    "Zone", "Html", "List", "Map",
];

/// The help of every `use` line that imports nothing RustScript has.
pub const NOT_AN_IMPORT_HELP: &str = "remove the line: built-in types (`Int`, `Decimal`, `String`, `List<T>`, `Map<K, V>`, ...) are always available. Only capabilities and packages are imported, as in `use std/sql::{Sql}`";

/// The message for such a line. It names the built-in type when that is
/// what the line tried to import.
pub fn not_an_import_message(imported_name: Option<&str>) -> String {
    match imported_name {
        Some(name) if BUILT_IN_TYPE_NAMES.contains(&name) => {
            format!("`{name}` is a built-in type and needs no import")
        }
        _ => "this `use` line is not a RustScript import".to_string(),
    }
}

const ONLY_LOOP_HELP: &str = "the only loop is `for`: `for item in items { ... }` goes through a list, `for i in 0..n { ... }` repeats n times, and `break` leaves it early (`for attempt in 0..limit { if done { break } ... }`)";

/// What to write instead of the Rust cast `value as target`.
fn cast_help(value: &Expr, target: &str) -> String {
    let value = match value {
        Expr::Ident(name, _) => name.clone(),
        _ => "value".to_string(),
    };
    match rust_names::rustscript_type_for(target).unwrap_or(target) {
        "Float" => format!(
            "convert with a function of the target type: `Float.from_int({value})` for an `Int`, `Float.from_decimal({value})` for a `Decimal`"
        ),
        "Int" => format!(
            "convert with a function of the target type: `Int.from_decimal({value})` for a `Decimal`, `Int.from_float({value})` for a `Float` (both cut off the fraction)"
        ),
        "Decimal" => format!(
            "convert with a function of the target type: `Decimal.from_int({value})` for an `Int`"
        ),
        "BigInt" => format!(
            "convert with a function of the target type: `BigInt.from_int({value})` for an `Int`"
        ),
        "String" => format!("put the value into text with string interpolation: `\"${{{value}}}\"`"),
        _ => "only numbers are converted, with a function of the target type: `Float.from_int(n)`, `Int.from_decimal(d)`, `Decimal.from_int(n)`"
            .to_string(),
    }
}

/// What to write instead of the Rust macro `name!(...)`. The formatting
/// macros have no function of the same shape: their `{}` placeholders are
/// string interpolation in RustScript.
fn macro_help(name: &str) -> String {
    match name {
        "format" => {
            "build text with string interpolation instead: `\"total: ${total}\"` (any expression goes into `${...}`)"
                .to_string()
        }
        "print" | "println" => format!(
            "call `{name}(...)` without `!` and build its text with string interpolation instead of `{{}}` placeholders: `{name}(\"total: ${{total}}\")`"
        ),
        _ => format!("call `{name}(...)` directly as a normal function without `!`"),
    }
}

/// `start..end` binds looser than arithmetic and the bit operators and
/// tighter than comparison, so `0..n - 1` is `0..(n - 1)`, `0..1 << k` is
/// `0..(1 << k)` and `0..n == other` is `(0..n) == other`.
const RANGE_LEFT_BP: u8 = 11;
const RANGE_RIGHT_BP: u8 = 12;
const UNARY_BP: u8 = 25;

struct Parser<'a> {
    file_id: u32,
    tokens: &'a [Token],
    /// The text the tokens were read from, empty when only tokens are known.
    source: &'a str,
    pos: usize,
    /// Where the effects of the signature read last start.
    last_effects_start: u32,
    allow_struct_lit: bool,
    accepted_since_error: usize,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Parser<'a> {
    fn cur(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().expect("tokens always ends with Eof"))
    }

    fn kind(&self) -> &TokenKind {
        &self.cur().kind
    }

    fn peek_kind(&self, offset: usize) -> &TokenKind {
        self.tokens
            .get(self.pos + offset)
            .map(|t| &t.kind)
            .unwrap_or(&TokenKind::Eof)
    }

    fn prev_span(&self) -> Span {
        self.tokens
            .get(self.pos.saturating_sub(1))
            .map(|t| t.span)
            .unwrap_or_else(|| Span::new(self.file_id, 0, 0))
    }

    fn advance(&mut self) -> &Token {
        let idx = self.pos;
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
            self.accepted_since_error = self.accepted_since_error.saturating_add(1);
        }
        &self.tokens[idx]
    }

    fn eat(&mut self, expected: &TokenKind) -> bool {
        if self.kind() == expected {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: &TokenKind) -> Span {
        if self.kind() == expected {
            self.advance().span
        } else {
            let cur = self.cur().clone();
            self.report(
                Diagnostic::error(
                    "parser",
                    format!(
                        "expected {}, found {}",
                        expected.describe(),
                        cur.kind.describe()
                    ),
                    cur.span,
                )
                .with_expected_found(expected.describe(), cur.kind.describe()),
            );
            cur.span
        }
    }

    fn expect_ident(&mut self, context: &str) -> (String, Span) {
        match self.kind().clone() {
            TokenKind::Ident(name) => {
                let span = self.advance().span;
                (name, span)
            }
            _ => {
                let cur = self.cur().clone();
                self.report(Diagnostic::error(
                    "parser",
                    format!("expected {context}, found {}", cur.kind.describe()),
                    cur.span,
                ));
                ("_error".to_string(), cur.span)
            }
        }
    }

    /// Records an error unless the parser is still recovering from the last
    /// one: until it has accepted `QUIET_TOKENS_AFTER_ERROR` tokens again, what
    /// it trips over is a consequence of that error, and reporting it buries
    /// the line the author must fix. A mistake further on is reported as usual.
    fn report(&mut self, diagnostic: Diagnostic) {
        // The line of an error about a spelling is understood, so it is not a
        // consequence of anything and it is not the start of a recovery.
        if diagnostic.phase == rsc_diagnostics::SPELLING {
            self.diagnostics.push(diagnostic);
            return;
        }
        if self.accepted_since_error >= QUIET_TOKENS_AFTER_ERROR {
            self.diagnostics.push(diagnostic);
        }
        self.accepted_since_error = 0;
    }

    /// Reads a `;`. One that ends its line and one between two statements of
    /// a line are both the other spelling of a line break, and are reported.
    fn eat_semi(&mut self) {
        if self.kind() != &TokenKind::Semi {
            return;
        }
        let span = self.advance().span;
        if self.cur().had_newline || matches!(self.kind(), TokenKind::RBrace | TokenKind::Eof) {
            self.report(
                Diagnostic::error("spelling", "a line does not end with `;`", span)
                    .with_help("remove the `;`")
                    .with_fix(span, ""),
            );
        } else {
            let next = self.cur().span.start;
            let line_break = format!("\n{}", self.indentation_at(span.start));
            self.report(
                Diagnostic::error("spelling", "statements are not separated by `;`", span)
                    .with_help("write each statement on its own line")
                    .with_fix(Span::new(span.file_id, span.start, next), line_break),
            );
        }
    }

    /// A statement is followed by a line break, a `}` or the end of the file.
    /// A `;` between two statements of a line is reported where it is read.
    fn require_line_break_after_statement(&mut self) {
        if self.pos == 0
            || self.accepted_since_error < QUIET_TOKENS_AFTER_ERROR
            || self.cur().had_newline
            || matches!(self.kind(), TokenKind::RBrace | TokenKind::Eof)
            || self.tokens[self.pos - 1].kind == TokenKind::Semi
        {
            return;
        }
        let end = self.tokens[self.pos - 1].span;
        let next = self.cur().span;
        let line_break = format!("\n{}", self.indentation_at(end.start));
        self.report(
            Diagnostic::error(
                "spelling",
                "each statement is written on its own line",
                next,
            )
            .with_help("write each statement on its own line")
            .with_fix(Span::new(end.file_id, end.end, next.start), line_break),
        );
    }

    /// `span` widened to the spaces right before it, so that removing it leaves no gap.
    fn with_spaces_before(&self, span: Span) -> Span {
        let mut start = span.start as usize;
        let bytes = self.source.as_bytes();
        while start > 0 && start <= bytes.len() && bytes[start - 1] == b' ' {
            start -= 1;
        }
        Span::new(span.file_id, start as u32, span.end)
    }

    /// `span` widened to a comma and the spaces right before it.
    fn with_comma_and_spaces_before(&self, span: Span) -> Span {
        let bytes = self.source.as_bytes();
        let mut start = span.start as usize;
        while start > 0 && start <= bytes.len() && bytes[start - 1] == b' ' {
            start -= 1;
        }
        if start > 0 && start <= bytes.len() && bytes[start - 1] == b',' {
            start -= 1;
        }
        while start > 0 && start <= bytes.len() && bytes[start - 1] == b' ' {
            start -= 1;
        }
        Span::new(span.file_id, start as u32, span.end)
    }

    /// `span` widened back over the whole line it starts, up to the end of the line before.
    fn with_line_before(&self, span: Span) -> Span {
        let mut start = span.start as usize;
        let bytes = self.source.as_bytes();
        while start > 0 && start <= bytes.len() && bytes[start - 1] == b' ' {
            start -= 1;
        }
        if start > 0 && start <= bytes.len() && bytes[start - 1] == b'\n' {
            start -= 1;
        }
        Span::new(span.file_id, start as u32, span.end)
    }

    /// The spaces at the start of the line `offset` is on.
    fn indentation_at(&self, offset: u32) -> String {
        let before = self.source.get(..offset as usize).unwrap_or("");
        let line = before.rsplit('\n').next().unwrap_or("");
        line.chars().take_while(|c| *c == ' ').collect()
    }

    /// The text of `span` as it was written, `None` when only tokens are known.
    fn text_of(&self, span: Span) -> Option<&'a str> {
        self.source
            .get(span.start as usize..span.end as usize)
            .filter(|text| !text.is_empty())
    }

    /// The last element of a list, map or argument list that is broken over
    /// several lines has a comma behind it, as in `[\n    1,\n    2,\n]`.
    fn require_comma_before_the_closing_line(&mut self, what: &str, has_elements: bool) {
        if !has_elements || !self.cur().had_newline || self.pos == 0 {
            return;
        }
        let last = &self.tokens[self.pos - 1];
        if last.kind != TokenKind::Comma {
            let span = last.span;
            self.report(
                Diagnostic::error(
                    "spelling",
                    format!(
                        "the last element of {what} broken over several lines is followed by a `,`"
                    ),
                    span,
                )
                .with_help("write a `,` after it")
                .with_fix(Span::new(span.file_id, span.end, span.end), ","),
            );
        }
    }

    /// `-> ()` behind a function is the other spelling of no `->` at all.
    fn parse_return_type(&mut self) -> Option<TypeExpr> {
        let arrow = self.cur().span;
        if !self.eat(&TokenKind::Arrow) {
            return None;
        }
        let is_unit = self.kind() == &TokenKind::LParen && self.peek_kind(1) == &TokenKind::RParen;
        let ty = self.parse_type();
        if is_unit && matches!(ty, TypeExpr::Unit(_)) {
            self.report(
                Diagnostic::error(
                    "spelling",
                    "a function that returns nothing has no `->`",
                    arrow.merge(ty.span()),
                )
                .with_help("remove `-> ()`: the type of \"no value\" is written only where a type is needed, as in `Result<(), Error>`")
                .with_fix(self.with_spaces_before(arrow.merge(ty.span())), ""),
            );
            return None;
        }
        Some(ty)
    }

    /// The last line of a function is its result, so `return` there is the
    /// other spelling of the value alone; and a `return` or `()` there in a
    /// function without a result does nothing.
    fn normalise_function_end(
        &mut self,
        has_result: bool,
        may_return_a_value: bool,
        body: &mut Block,
    ) {
        let Some(tail) = body.tail.take() else {
            return;
        };
        match *tail {
            Expr::Return(Some(value), span) => {
                let help = match self.text_of(value.span()) {
                    Some(text) => format!("write `{text}` as the last line"),
                    None => "write the value alone as the last line".to_string(),
                };
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "the last line of a function is its result, without `return`",
                        span,
                    )
                    .with_help(help)
                    .with_fix(Span::new(span.file_id, span.start, value.span().start), ""),
                );
                body.tail = Some(value);
            }
            Expr::Return(None, span) if !has_result => {
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "`return` as the last line of a function without a result does nothing",
                        span,
                    )
                    .with_help("remove the line")
                    .with_fix(self.with_line_before(span), ""),
                );
            }
            Expr::Unit(span) if !has_result && !may_return_a_value => {
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "`()` as the last line of a function without a result does nothing",
                        span,
                    )
                    .with_help("remove the line")
                    .with_fix(self.with_line_before(span), ""),
                );
            }
            other => body.tail = Some(Box::new(other)),
        }
    }

    /// Whether the `(` here is closed directly before the `{` of a body, so
    /// that the parentheses hold the whole condition of an `if` or the whole
    /// list of a `for`.
    fn parentheses_span_to_the_body(&self) -> bool {
        if self.kind() != &TokenKind::LParen {
            return false;
        }
        let mut depth = 0usize;
        for (offset, token) in self.tokens[self.pos..].iter().enumerate() {
            match token.kind {
                TokenKind::LParen => depth += 1,
                TokenKind::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        return offset > 1 && self.peek_kind(offset + 1) == &TokenKind::LBrace;
                    }
                }
                TokenKind::Eof => return false,
                _ => {}
            }
        }
        false
    }

    /// Error recovery for list loops: when an iteration consumed nothing, the
    /// current token can never be parsed here, so it is skipped. Without this a
    /// malformed list makes the parser loop forever.
    fn skip_token_if_stuck(&mut self, before: usize) {
        if self.pos == before && self.kind() != &TokenKind::Eof {
            self.pos += 1;
        }
    }

    fn synchronize_item(&mut self) {
        while !matches!(
            self.kind(),
            TokenKind::Pub
                | TokenKind::Fn
                | TokenKind::Struct
                | TokenKind::Enum
                | TokenKind::Interface
                | TokenKind::Impl
                | TokenKind::Capability
                | TokenKind::Const
                | TokenKind::Use
                | TokenKind::Test
                | TokenKind::Eof
        ) {
            self.advance();
        }
    }

    fn parse_module(&mut self) -> Module {
        let start = self.cur().span;
        let mut items = Vec::new();
        while self.kind() != &TokenKind::Eof {
            let before = self.pos;
            if let Some(item) = self.parse_item() {
                items.push(item);
            } else {
                self.synchronize_item();
                if self.pos == before && self.kind() != &TokenKind::Eof {
                    self.advance();
                }
            }
        }
        let end = self.prev_span();
        Module {
            items,
            span: start.merge(end),
        }
    }

    fn parse_item(&mut self) -> Option<Item> {
        let start = self.cur().span;
        let is_pub = self.eat(&TokenKind::Pub);

        match self.kind() {
            TokenKind::Use => {
                if is_pub {
                    self.report(
                        Diagnostic::error("parser", "`use` imports cannot be marked `pub`", start)
                            .with_help("remove `pub` before `use`"),
                    );
                }
                Some(Item::Use(self.parse_use()))
            }
            TokenKind::Struct => Some(Item::Struct(self.parse_struct(is_pub, start))),
            TokenKind::Enum => Some(Item::Enum(self.parse_enum(is_pub, start))),
            TokenKind::Interface => Some(Item::Interface(self.parse_interface(is_pub, start))),
            TokenKind::Impl => {
                if is_pub {
                    self.report(
                        Diagnostic::error("parser", "`impl` blocks are not marked `pub`", start)
                            .with_help("mark individual methods inside `impl` as `pub fn` instead"),
                    );
                }
                Some(Item::Impl(self.parse_impl(start)))
            }
            TokenKind::Capability => Some(Item::Capability(self.parse_capability(is_pub, start))),
            TokenKind::Const => self.parse_const(is_pub, start).map(Item::Const),
            TokenKind::Fn => Some(self.parse_fn_item(is_pub, start)),
            TokenKind::Test => {
                if is_pub {
                    self.diagnostics.push(Diagnostic::error(
                        "parser",
                        "`test` blocks are not `pub`",
                        start,
                    ));
                }
                Some(Item::Test(self.parse_test()))
            }
            _ => {
                let cur = self.cur().clone();
                self.report(
                    Diagnostic::error(
                        "parser",
                        format!("expected top-level item, found {}", cur.kind.describe()),
                        cur.span,
                    )
                    .with_help(
                        "top-level files contain `use`, `struct`, `enum`, `interface`, `impl`, `capability`, `fn`, `const`, or `test`",
                    ),
                );
                None
            }
        }
    }

    fn parse_const(&mut self, is_pub: bool, start: Span) -> Option<ConstDecl> {
        self.expect(&TokenKind::Const);
        let (name, name_span) = self.expect_ident("constant name");
        if self.kind() != &TokenKind::Colon {
            self.report(
                Diagnostic::error(
                    "parser",
                    format!("`const {name}` needs its type"),
                    name_span,
                )
                .with_help("write the type after the name, as in `const MAX: Int = 10`"),
            );
            return None;
        }
        self.advance();
        let ty = self.parse_type();
        self.expect(&TokenKind::Eq);
        let value = self.parse_expr();
        self.eat_semi();
        Some(ConstDecl {
            is_pub,
            name,
            ty,
            value,
            span: start.merge(self.prev_span()),
        })
    }

    fn parse_use(&mut self) -> UseDecl {
        let start = self.expect(&TokenKind::Use);
        let mut path = Vec::new();
        let (first, _) = self.expect_ident("module name");
        path.push(first);
        while self.eat(&TokenKind::Slash) {
            let (seg, _) = self.expect_ident("module path segment");
            path.push(seg);
        }
        if self.kind() == &TokenKind::Dot {
            return self.reject_foreign_use(start, path);
        }
        let mut symbols = Vec::new();
        if self.eat(&TokenKind::ColonColon) {
            if self.eat(&TokenKind::Star) {
                self.report(
                    Diagnostic::error(
                        "parser",
                        "wildcard imports (`use ...::*`) are forbidden in RustScript",
                        self.prev_span(),
                    )
                    .with_help("import explicit names (`use std/sql::{Sql}`) or use the module name directly"),
                );
            } else if self.eat(&TokenKind::LBrace) {
                while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
                    let before = self.pos;
                    let (sym, _) = self.expect_ident("imported symbol");
                    symbols.push(sym);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    self.skip_token_if_stuck(before);
                }
                self.expect(&TokenKind::RBrace);
            } else {
                let (sym, sym_span) = self.expect_ident("imported symbol");
                if self.kind() == &TokenKind::ColonColon {
                    return self.reject_foreign_use(start, path);
                }
                let module = path.join("/");
                // A lower-case name, a built-in type or a Rust path is not a
                // RustScript import at all; the import check says what it is.
                let is_import_of_a_type = sym.starts_with(char::is_uppercase)
                    && !BUILT_IN_TYPE_NAMES.contains(&sym.as_str())
                    && rust_names::rustscript_type_for(&sym).is_none()
                    && path != ["std"];
                if is_import_of_a_type {
                    self.report(
                        Diagnostic::error(
                            "spelling",
                            format!("`use {module}::{sym}` names what it imports without braces"),
                            start.merge(sym_span),
                        )
                        .with_help(format!("write `use {module}::{{{sym}}}`")),
                    );
                }
                symbols.push(sym);
            }
        }
        self.eat_semi();
        UseDecl {
            path,
            symbols,
            span: start.merge(self.prev_span()),
        }
    }

    /// A `use` line in the shape of another language (`use decimal.Decimal;`,
    /// `use std::collections::HashMap;`), written mostly to import a type
    /// that is built in. The path is not interpreted: the rest of the line is
    /// skipped and reported once.
    fn reject_foreign_use(&mut self, start: Span, path: Vec<String>) -> UseDecl {
        let mut last_name = None;
        while !self.cur().had_newline && !matches!(self.kind(), TokenKind::Semi | TokenKind::Eof) {
            if let TokenKind::Ident(name) = self.kind() {
                last_name = Some(name.clone());
            }
            self.advance();
        }
        self.eat(&TokenKind::Semi);
        let span = start.merge(self.prev_span());

        let message = not_an_import_message(last_name.as_deref());
        self.report(Diagnostic::error("parser", message, span).with_help(NOT_AN_IMPORT_HELP));
        UseDecl {
            path,
            symbols: Vec::new(),
            span,
        }
    }

    /// The type parameters of a struct, an enum or an interface: none of
    /// them takes a bound.
    fn parse_type_params(&mut self) -> Vec<String> {
        let (params, bounds) = self.parse_bounded_type_params("f");
        if let Some(bound) = bounds.first() {
            self.report(
                Diagnostic::error(
                    "parser",
                    "a generic type takes no bound",
                    bound.span,
                )
                .with_help(
                    "write the bound on the function or the `impl` that needs it, as in `fn max<T: Ordered>(a: T, b: T) -> T`",
                ),
            );
        }
        params
    }

    /// The type parameters of a function or an `impl`, each with at most one
    /// bound: `<T: Ordered, U>`. `function` names the function in the help of
    /// a bound that is not `Equatable` or `Ordered`.
    fn parse_bounded_type_params(&mut self, function: &str) -> (Vec<String>, Vec<TypeBound>) {
        let mut params = Vec::new();
        let mut bounds = Vec::new();
        if self.eat(&TokenKind::Lt) {
            while self.kind() != &TokenKind::Gt && self.kind() != &TokenKind::Eof {
                let before = self.pos;
                let (name, name_span) = self.expect_ident("type parameter");
                params.push(name.clone());
                if self.kind() == &TokenKind::Colon {
                    self.advance();
                    let (written, bound_span) = self.expect_ident("bound");
                    let span = name_span.merge(bound_span);
                    match written.as_str() {
                        "Equatable" => bounds.push(TypeBound {
                            param: name,
                            bound: Bound::Equatable,
                            span,
                        }),
                        "Ordered" => bounds.push(TypeBound {
                            param: name,
                            bound: Bound::Ordered,
                            span,
                        }),
                        _ => self.report(
                            Diagnostic::error(
                                "parser",
                                "a generic takes only `Equatable` or `Ordered` as a bound",
                                bound_span,
                            )
                            .with_help(format!(
                                "take the interface as the parameter type: `fn {function}(x: {written})`"
                            )),
                        ),
                    }
                    if self.kind() == &TokenKind::Plus {
                        self.report(
                            Diagnostic::error(
                                "parser",
                                "a generic takes one bound",
                                self.cur().span,
                            )
                            .with_help("`Ordered` implies `Equatable`: write `<T: Ordered>`"),
                        );
                        while !matches!(
                            self.kind(),
                            TokenKind::Comma | TokenKind::Gt | TokenKind::Eof
                        ) {
                            self.advance();
                        }
                    }
                }
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
                self.skip_token_if_stuck(before);
            }
            self.expect(&TokenKind::Gt);
        }
        (params, bounds)
    }

    fn parse_struct(&mut self, is_pub: bool, start: Span) -> StructDecl {
        self.expect(&TokenKind::Struct);
        let (name, _) = self.expect_ident("struct name");
        let type_params = self.parse_type_params();
        self.expect(&TokenKind::LBrace);
        let fields = self.parse_field_decls();
        let end = self.expect(&TokenKind::RBrace);
        StructDecl {
            is_pub,
            name,
            type_params,
            fields,
            span: start.merge(end),
        }
    }

    fn parse_field_decls(&mut self) -> Vec<FieldDecl> {
        let mut fields = Vec::new();
        while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            let f_start = self.cur().span;
            let f_pub = self.eat(&TokenKind::Pub);
            let (name, _) = self.expect_ident("field name");
            self.expect(&TokenKind::Colon);
            let ty = self.parse_type();
            let default = if self.eat(&TokenKind::Eq) {
                Some(self.parse_expr())
            } else {
                None
            };
            let f_span = f_start.merge(self.prev_span());
            if !self.eat(&TokenKind::Comma) && self.pos != before && self.field_follows() {
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "the fields of a struct are separated by commas",
                        f_span,
                    )
                    .with_help(format!("write a `,` after the field `{name}`")),
                );
            }
            fields.push(FieldDecl {
                is_pub: f_pub,
                name,
                ty,
                default,
                span: f_span,
            });
            self.skip_token_if_stuck(before);
        }
        fields
    }

    /// Whether another field or variant starts here.
    fn field_follows(&self) -> bool {
        matches!(self.kind(), TokenKind::Ident(_) | TokenKind::Pub)
    }

    fn parse_enum(&mut self, is_pub: bool, start: Span) -> EnumDecl {
        self.expect(&TokenKind::Enum);
        let (name, _) = self.expect_ident("enum name");
        let type_params = self.parse_type_params();
        self.expect(&TokenKind::LBrace);
        let mut variants = Vec::new();
        while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            let v_start = self.cur().span;
            let (v_name, _) = self.expect_ident("variant name");
            let kind = if self.eat(&TokenKind::LBrace) {
                let fields = self.parse_field_decls();
                self.expect(&TokenKind::RBrace);
                VariantKind::Struct(fields)
            } else if self.eat(&TokenKind::LParen) {
                let open = self.prev_span();
                let mut tys = Vec::new();
                while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
                    let before = self.pos;
                    tys.push(self.parse_type());
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    self.skip_token_if_stuck(before);
                }
                let close = self.expect(&TokenKind::RParen);
                if tys.is_empty() {
                    self.report(
                        Diagnostic::error(
                            "spelling",
                            "a variant without data is written without `()`",
                            open.merge(close),
                        )
                        .with_help(format!("write `{v_name}`"))
                        .with_fix(open.merge(close), ""),
                    );
                    VariantKind::Unit
                } else {
                    VariantKind::Tuple(tys)
                }
            } else {
                VariantKind::Unit
            };
            let v_span = v_start.merge(self.prev_span());
            if !self.eat(&TokenKind::Comma) && self.pos != before && self.field_follows() {
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "the variants of an enum are separated by commas",
                        v_span,
                    )
                    .with_help(format!("write a `,` after the variant `{v_name}`")),
                );
            }
            variants.push(VariantDecl {
                name: v_name,
                kind,
                span: v_span,
            });
            self.skip_token_if_stuck(before);
        }
        let end = self.expect(&TokenKind::RBrace);
        EnumDecl {
            is_pub,
            name,
            type_params,
            variants,
            span: start.merge(end),
        }
    }

    fn parse_interface(&mut self, is_pub: bool, start: Span) -> InterfaceDecl {
        self.expect(&TokenKind::Interface);
        let (name, _) = self.expect_ident("interface name");
        let type_params = self.parse_type_params();
        self.expect(&TokenKind::LBrace);
        let mut methods = Vec::new();
        while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            let m_start = self.cur().span;
            if self.eat(&TokenKind::Pub) {
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "a method of an interface is not marked `pub`",
                        m_start,
                    )
                    .with_help("remove `pub`: every method of an interface can be called wherever the interface is visible"),
                );
            }
            methods.push(self.parse_fn_sig(false, m_start, true));
            self.eat_semi();
            self.skip_token_if_stuck(before);
        }
        let end = self.expect(&TokenKind::RBrace);
        InterfaceDecl {
            is_pub,
            name,
            type_params,
            methods,
            span: start.merge(end),
        }
    }

    fn parse_impl(&mut self, start: Span) -> ImplDecl {
        self.expect(&TokenKind::Impl);
        let (type_params, bounds) = self.parse_bounded_type_params("f");
        let (first_name, _) = self.expect_ident("target or interface name");
        let mut first_type_args = Vec::new();
        let first_args_start = self.cur().span;
        let mut target_args_span = None;
        if self.eat(&TokenKind::Lt) {
            while self.kind() != &TokenKind::Gt && self.kind() != &TokenKind::Eof {
                let before = self.pos;
                first_type_args.push(self.parse_type());
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
                self.skip_token_if_stuck(before);
            }
            let end = self.expect(&TokenKind::Gt);
            target_args_span = Some(first_args_start.merge(end));
        }

        let mut target_args = Vec::new();
        let (interface, interface_type_args, target) = if self.eat(&TokenKind::For) {
            target_args_span = None;
            let (target_name, target_span) = self.expect_ident("target type name");
            if BUILT_IN_TYPE_NAMES.contains(&target_name.as_str()) {
                self.report(
                    Diagnostic::error(
                        "parser",
                        format!(
                            "an interface is implemented by a struct or an enum, not by `{target_name}`"
                        ),
                        target_span,
                    )
                    .with_help(format!(
                        "wrap the value in a struct, as in `struct Wrapped {{ value: {target_name} }}`, and write `impl {first_name} for Wrapped`"
                    )),
                );
            }
            let args_start = self.cur().span;
            if self.kind() == &TokenKind::Lt {
                let _ = self.parse_type_params();
                target_args_span = Some(args_start.merge(self.prev_span()));
            }
            (Some(first_name), first_type_args, target_name)
        } else {
            // Type arguments are written on a built-in target only when one
            // of them is not just the impl's own parameter: `impl List<Int>`,
            // `impl<V> Map<String, V>`. `impl<T> List<T>` is `impl<T> List`.
            let only_own_parameters = first_type_args
                .iter()
                .map(type_text)
                .collect::<Option<Vec<String>>>()
                .is_some_and(|args| args == type_params);
            if BUILT_IN_TYPE_NAMES.contains(&first_name.as_str()) && !only_own_parameters {
                target_args = std::mem::take(&mut first_type_args);
                target_args_span = None;
            }
            (None, Vec::new(), first_name)
        };
        if let Some(span) = target_args_span {
            let parameters = if type_params.is_empty() {
                String::new()
            } else {
                format!("<{}>", type_params.join(", "))
            };
            let written = match &interface {
                Some(name) => {
                    let args: Option<Vec<String>> =
                        interface_type_args.iter().map(type_text).collect();
                    let args = match args {
                        Some(args) if !args.is_empty() => format!("<{}>", args.join(", ")),
                        _ => String::new(),
                    };
                    format!("impl{parameters} {name}{args} for {target}")
                }
                None => format!("impl{parameters} {target}"),
            };
            self.report(
                Diagnostic::error(
                    "spelling",
                    "the type of an `impl` is written without type arguments".to_string(),
                    span,
                )
                .with_help(format!(
                    "write `{written}`: the type parameters belong to the `impl`, as in `impl<T> Box {{ ... }}`"
                )),
            );
        }

        self.expect(&TokenKind::LBrace);
        let mut methods = Vec::new();
        let mut native = Vec::new();
        while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            let m_start = self.cur().span;
            let m_pub = self.eat(&TokenKind::Pub);
            if self.kind() == &TokenKind::Fn {
                let sig = self.parse_fn_sig(m_pub, m_start, true);
                if matches!(
                    self.kind(),
                    TokenKind::RBrace | TokenKind::Fn | TokenKind::Pub | TokenKind::Eof
                ) {
                    native.push(sig);
                } else {
                    let mut body = self.parse_block();
                    self.normalise_function_end(sig.return_type.is_some(), false, &mut body);
                    let span = m_start.merge(body.span);
                    methods.push(FnDecl { sig, body, span });
                }
            } else {
                let cur = self.cur().clone();
                self.report(Diagnostic::error(
                    "parser",
                    format!(
                        "expected method `fn` in `impl`, found {}",
                        cur.kind.describe()
                    ),
                    cur.span,
                ));
                self.advance();
            }
            self.skip_token_if_stuck(before);
        }
        let end = self.expect(&TokenKind::RBrace);
        ImplDecl {
            type_params,
            bounds,
            interface,
            interface_type_args,
            target,
            target_args,
            methods,
            native,
            module: String::new(),
            span: start.merge(end),
        }
    }

    fn parse_capability(&mut self, is_pub: bool, start: Span) -> CapabilityDecl {
        self.expect(&TokenKind::Capability);
        let (name, _) = self.expect_ident("capability name");
        let mut methods = Vec::new();
        if self.eat(&TokenKind::LBrace) {
            while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
                let before = self.pos;
                let m_start = self.cur().span;
                if self.eat(&TokenKind::Pub) {
                    self.report(
                        Diagnostic::error(
                            "spelling",
                            "a method of a capability is not marked `pub`",
                            m_start,
                        )
                        .with_help("remove `pub`: every method of a capability can be called wherever the capability is visible"),
                    );
                }
                let mut sig = self.parse_fn_sig(false, m_start, false);
                self.reject_effects_of_a_capability_method(&name, &mut sig);
                methods.push(sig);
                self.eat_semi();
                self.skip_token_if_stuck(before);
            }
            self.expect(&TokenKind::RBrace);
        } else {
            self.report(
                Diagnostic::error(
                    "spelling",
                    format!("`capability {name}` has no braces"),
                    start.merge(self.prev_span()),
                )
                .with_help(format!("write `capability {name} {{}}`")),
            );
        }
        CapabilityDecl {
            is_pub,
            name,
            methods,
            span: start.merge(self.prev_span()),
        }
    }

    /// `fn put(key: String) !Store` in `capability Store`: every method of a
    /// capability has its effect, so naming it changes nothing.
    fn reject_effects_of_a_capability_method(&mut self, capability: &str, sig: &mut FnSig) {
        if !sig.capabilities.iter().any(|effect| effect == capability) {
            return;
        }
        let written = format!("!{capability}");
        let only_own = sig.capabilities.len() == 1;
        let help = match self
            .source
            .get(sig.span.start as usize..self.last_effects_start as usize)
        {
            Some(line) if only_own && !line.trim().is_empty() => {
                format!("write `{}`", line.trim_end())
            }
            _ => format!("remove `{written}`"),
        };
        let span = Span::new(sig.span.file_id, self.last_effects_start, sig.span.end);
        self.report(
            Diagnostic::error(
                "spelling",
                format!(
                    "`{written}` on a method of `capability {capability}` does nothing: every method has the effect of its capability"
                ),
                span,
            )
            .with_help(help)
            .with_fix(self.with_spaces_before(span), ""),
        );
        sig.capabilities.retain(|effect| effect != capability);
    }

    /// A function, or its signature alone where the next item or the end of
    /// the file follows it: the contract of a native leaf declares the
    /// functions of its library that way. Anything else after a signature is
    /// a body that lost its `{`, and is reported as one.
    fn parse_fn_item(&mut self, is_pub: bool, start: Span) -> Item {
        let sig = self.parse_fn_sig(is_pub, start, false);
        let ends_here = matches!(
            self.kind(),
            TokenKind::Semi
                | TokenKind::Eof
                | TokenKind::Pub
                | TokenKind::Use
                | TokenKind::Struct
                | TokenKind::Enum
                | TokenKind::Interface
                | TokenKind::Impl
                | TokenKind::Capability
                | TokenKind::Const
                | TokenKind::Fn
                | TokenKind::Test
        );
        if ends_here {
            self.eat_semi();
            return Item::FnSig(sig);
        }
        let mut body = self.parse_block();
        self.normalise_function_end(sig.return_type.is_some(), false, &mut body);
        let span = start.merge(body.span);
        Item::Fn(FnDecl { sig, body, span })
    }

    /// A parameter with a default comes after every parameter without one,
    /// so that a call leaves out only the last arguments.
    fn require_defaults_last(&mut self, params: &[Param]) {
        let Some(first_default) = params.iter().position(|param| param.default.is_some()) else {
            return;
        };
        let Some(misplaced) = params[first_default..]
            .iter()
            .find(|param| param.default.is_none())
        else {
            return;
        };
        let (required, optional): (Vec<&Param>, Vec<&Param>) =
            params.iter().partition(|param| param.default.is_none());
        let texts: Option<Vec<&str>> = required
            .into_iter()
            .chain(optional)
            .map(|param| self.text_of(param.span))
            .collect();
        let mut diagnostic = Diagnostic::error(
            "spelling",
            "a parameter with a default comes after every parameter without one",
            misplaced.span,
        );
        if let Some(texts) = texts {
            diagnostic =
                diagnostic.with_help(format!("write the parameters as `({})`", texts.join(", ")));
        }
        self.report(diagnostic);
    }

    fn parse_fn_sig(&mut self, is_pub: bool, start: Span, allow_self: bool) -> FnSig {
        self.expect(&TokenKind::Fn);
        let (name, _) = self.expect_ident("function name");
        let (type_params, bounds) = self.parse_bounded_type_params(&name);
        self.expect(&TokenKind::LParen);

        let mut receiver = Receiver::None;
        let mut params = Vec::new();

        if allow_self {
            if self.kind() == &TokenKind::SelfKw {
                self.advance();
                receiver = Receiver::SelfVal;
                self.eat(&TokenKind::Comma);
            } else if self.kind() == &TokenKind::Mut && self.peek_kind(1) == &TokenKind::SelfKw {
                self.advance();
                self.advance();
                receiver = Receiver::MutSelf;
                self.eat(&TokenKind::Comma);
            }
        }

        while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            let p_start = self.cur().span;
            let (p_name, _) = self.expect_ident("parameter name");
            self.expect(&TokenKind::Colon);
            let ty = self.parse_type();
            let default = if self.eat(&TokenKind::Eq) {
                Some(self.parse_expr())
            } else {
                None
            };
            params.push(Param {
                name: p_name,
                ty,
                default,
                span: p_start.merge(self.prev_span()),
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_token_if_stuck(before);
        }
        self.expect(&TokenKind::RParen);
        self.require_defaults_last(&params);

        let return_type = self.parse_return_type();

        let capabilities = self.parse_capability_annotations();
        let span = start.merge(self.prev_span());
        let requires = self.parse_requirements();

        FnSig {
            is_pub,
            name,
            type_params,
            bounds,
            receiver,
            params,
            return_type,
            capabilities,
            requires,
            span,
        }
    }

    /// The `requires <condition> else "<message>"` lines after a signature.
    fn parse_requirements(&mut self) -> Vec<Requirement> {
        let mut requires = Vec::new();
        while self.kind() == &TokenKind::Requires {
            let before = self.pos;
            let start = self.advance().span;
            let condition = self.parse_expr();
            let condition_span = condition.span();
            let text = self
                .source
                .get(condition_span.start as usize..condition_span.end as usize)
                .unwrap_or_default()
                .trim()
                .to_string();
            self.expect(&TokenKind::Else);
            let message = match self.kind().clone() {
                TokenKind::StringLit(message) => {
                    self.advance();
                    message
                }
                _ => {
                    let cur = self.cur().clone();
                    self.report(
                        Diagnostic::error(
                            "parser",
                            format!(
                                "expected the message of `requires` as a string literal, found {}",
                                cur.kind.describe()
                            ),
                            cur.span,
                        )
                        .with_help("write `requires n > 0 else \"n is positive\"`: the message is plain text, without `${...}`"),
                    );
                    String::new()
                }
            };
            requires.push(Requirement {
                condition,
                text,
                message,
                span: start.merge(self.prev_span()),
            });
            self.skip_token_if_stuck(before);
        }
        requires
    }

    fn parse_capability_annotations(&mut self) -> Vec<String> {
        let mut caps = Vec::new();
        let start = self.cur().span;
        self.last_effects_start = start.start;
        let mut without_mark = false;
        if self.eat(&TokenKind::Bang) {
            loop {
                let (cap, _) = self.expect_ident("capability name");
                caps.push(cap);
                if self.kind() != &TokenKind::Comma {
                    break;
                }
                if self.peek_kind(1) == &TokenKind::Bang {
                    self.advance();
                    self.advance();
                } else if matches!(self.peek_kind(1), TokenKind::Ident(_))
                    && self.peek_kind(2) != &TokenKind::Colon
                {
                    // A name without `!`: the next effect in the other spelling, not the
                    // next parameter (`name: Type`) of a list this type is in.
                    self.advance();
                    without_mark = true;
                } else {
                    break;
                }
            }
        }
        if without_mark {
            let one_way: Vec<String> = caps.iter().map(|cap| format!("!{cap}")).collect();
            self.report(
                Diagnostic::error(
                    "spelling",
                    "every effect of a function has its own `!`",
                    start.merge(self.prev_span()),
                )
                .with_help(format!("write `{}`", one_way.join(", "))),
            );
        }
        caps
    }

    fn parse_test(&mut self) -> TestDecl {
        let start = self.expect(&TokenKind::Test);
        let name = match self.kind().clone() {
            TokenKind::StringLit(s) => {
                self.advance();
                s
            }
            _ => {
                let cur = self.cur().clone();
                self.report(
                    Diagnostic::error("parser", "expected string literal test name", cur.span)
                        .with_help("write `test \"describes behavior\" { ... }`"),
                );
                "unnamed".to_string()
            }
        };
        let body = self.parse_block();
        let span = start.merge(body.span);
        TestDecl { name, body, span }
    }

    // --- Types ---

    /// Reports a Rust borrow `&x`, `&mut x` or `&Type` once and consumes the
    /// `&` and a following `mut`, so the operand behind it is still parsed.
    fn report_borrow(&mut self) {
        let span = self.advance().span;
        self.eat(&TokenKind::Mut);
        self.report(
            Diagnostic::error("parser", "`&` borrows are not used in RustScript", span)
                .with_help("values are passed by value in RustScript, remove the `&`"),
        );
    }

    fn parse_type(&mut self) -> TypeExpr {
        if self.kind() == &TokenKind::Amp {
            self.report_borrow();
        }
        let mut base = match self.kind().clone() {
            TokenKind::LParen => {
                let start = self.advance().span;
                if self.eat(&TokenKind::RParen) {
                    TypeExpr::Unit(start.merge(self.prev_span()))
                } else {
                    let mut elems = Vec::new();
                    while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
                        let before = self.pos;
                        elems.push(self.parse_type());
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        self.skip_token_if_stuck(before);
                    }
                    let end = self.expect(&TokenKind::RParen);
                    if elems.len() == 1 {
                        let inner = elems.pop().unwrap();
                        if matches!(inner, TypeExpr::Optional(..))
                            && self.kind() == &TokenKind::Question
                        {
                            return self.reject_nested_optional(inner, start.merge(end));
                        }
                        let help = match type_text(&inner) {
                            Some(text) => format!("write `{text}`"),
                            None => "write the type without the parentheses".to_string(),
                        };
                        self.report(
                            Diagnostic::error(
                                "spelling",
                                "parentheses around one type are not used",
                                start.merge(end),
                            )
                            .with_help(help),
                        );
                        inner
                    } else {
                        TypeExpr::Tuple(elems, start.merge(end))
                    }
                }
            }
            TokenKind::Fn => {
                let start = self.advance().span;
                self.expect(&TokenKind::LParen);
                let mut params = Vec::new();
                while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
                    let before = self.pos;
                    params.push(self.parse_type());
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    self.skip_token_if_stuck(before);
                }
                let close = self.expect(&TokenKind::RParen);
                let ret = if self.eat(&TokenKind::Arrow) {
                    self.parse_type()
                } else {
                    let texts: Option<Vec<String>> = params.iter().map(type_text).collect();
                    let help = match texts {
                        Some(texts) => format!("write `fn({}) -> ()`", texts.join(", ")),
                        None => "write `-> ()` after the parentheses".to_string(),
                    };
                    self.report(
                        Diagnostic::error(
                            "spelling",
                            "a function type has a result type, `()` when it has none",
                            start.merge(close),
                        )
                        .with_help(help),
                    );
                    TypeExpr::Unit(self.prev_span())
                };
                let capabilities = self.parse_capability_annotations();
                let span = start.merge(self.prev_span());
                TypeExpr::Fn {
                    params,
                    ret: Box::new(ret),
                    capabilities,
                    span,
                }
            }
            TokenKind::Ident(name) => {
                let start = self.advance().span;
                let mut full_name = name;
                while self.eat(&TokenKind::ColonColon) {
                    let (seg, _) = self.expect_ident("type path segment");
                    full_name.push_str("::");
                    full_name.push_str(&seg);
                }
                let mut args = Vec::new();
                if self.eat(&TokenKind::Lt) {
                    while self.kind() != &TokenKind::Gt && self.kind() != &TokenKind::Eof {
                        let before = self.pos;
                        args.push(self.parse_type());
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        self.skip_token_if_stuck(before);
                    }
                    self.expect(&TokenKind::Gt);
                }
                TypeExpr::Named {
                    name: full_name,
                    args,
                    span: start.merge(self.prev_span()),
                }
            }
            _ => {
                let cur = self.cur().clone();
                self.report(Diagnostic::error(
                    "parser",
                    format!("expected type annotation, found {}", cur.kind.describe()),
                    cur.span,
                ));
                self.advance();
                TypeExpr::Unit(cur.span)
            }
        };

        while self.eat(&TokenKind::Question) {
            if matches!(base, TypeExpr::Optional(..)) {
                let whole = base.span().merge(self.prev_span());
                return self.reject_nested_optional(base, whole);
            }
            let span = base.span().merge(self.prev_span());
            base = TypeExpr::Optional(Box::new(base), span);
        }
        base
    }

    /// `(Int?)?`: an optional holds a value or nothing, never an optional.
    fn reject_nested_optional(&mut self, inner: TypeExpr, span: Span) -> TypeExpr {
        while self.eat(&TokenKind::Question) {}
        let span = span.merge(self.prev_span());
        let value = match &inner {
            TypeExpr::Optional(value, _) => type_text(value),
            _ => None,
        }
        .unwrap_or_else(|| "T".to_string());
        self.report(
            Diagnostic::error("parser", "an optional of an optional is not allowed", span)
                .with_help(format!(
                    "to tell more than \"a value or nothing\" apart, use a `Result<{value}, String>`, or an enum with a variant for each case: `enum Lookup {{ Found({value}), Missing, Unset }}`"
                )),
        );
        inner
    }

    // --- Blocks & Statements ---

    fn parse_block(&mut self) -> Block {
        let start = self.expect(&TokenKind::LBrace);
        let prev_allow = self.allow_struct_lit;
        self.allow_struct_lit = true;

        let mut stmts = Vec::new();
        let mut tail = None;

        while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            match self.kind() {
                TokenKind::Let => {
                    stmts.push(self.parse_let_stmt());
                }
                TokenKind::Var => {
                    stmts.push(self.parse_var_stmt());
                }
                TokenKind::Const => {
                    let start = self.cur().span;
                    self.report(
                        Diagnostic::error("parser", "a `const` is a top-level item", start)
                            .with_help(
                                "write it outside the function, or use `let` for a value inside it",
                            ),
                    );
                    let start = self.cur().span;
                    self.parse_const(false, start);
                }
                _ => {
                    let expr = self.parse_expr();
                    if let Some(op) = self.match_assign_op() {
                        let rhs = self.parse_expr();
                        let span = expr.span().merge(rhs.span());
                        self.eat_semi();
                        stmts.push(Stmt::Assign {
                            target: expr,
                            op,
                            value: rhs,
                            span,
                        });
                    } else if self.kind() == &TokenKind::Semi {
                        self.eat_semi();
                        stmts.push(Stmt::Expr(expr));
                    } else if self.kind() == &TokenKind::RBrace {
                        tail = Some(Box::new(expr));
                    } else {
                        stmts.push(Stmt::Expr(expr));
                    }
                }
            }
            self.require_line_break_after_statement();
            self.skip_token_if_stuck(before);
        }

        self.allow_struct_lit = prev_allow;
        let end = self.expect(&TokenKind::RBrace);
        Block {
            stmts,
            tail,
            span: start.merge(end),
        }
    }

    fn match_assign_op(&mut self) -> Option<AssignOp> {
        let op = match self.kind() {
            TokenKind::Eq => AssignOp::Assign,
            TokenKind::PlusEq => AssignOp::AddAssign,
            TokenKind::MinusEq => AssignOp::SubAssign,
            TokenKind::StarEq => AssignOp::MulAssign,
            TokenKind::SlashEq => AssignOp::DivAssign,
            TokenKind::AmpEq => AssignOp::BitAndAssign,
            TokenKind::PipeEq => AssignOp::BitOrAssign,
            TokenKind::CaretEq => AssignOp::BitXorAssign,
            TokenKind::Lt if self.joined_with_next(&TokenKind::LtEq) => {
                self.advance();
                AssignOp::ShlAssign
            }
            TokenKind::Gt if self.joined_with_next(&TokenKind::GtEq) => {
                self.advance();
                AssignOp::ShrAssign
            }
            _ => return None,
        };
        self.advance();
        Some(op)
    }

    /// Whether the next token is `kind` and touches the current one. The
    /// lexer reads `>>` as two `>`, so that `List<List<Int>>` closes two
    /// lists; written without a space between them, they are a shift.
    fn joined_with_next(&self, kind: &TokenKind) -> bool {
        self.peek_kind(1) == kind
            && self
                .tokens
                .get(self.pos + 1)
                .is_some_and(|next| next.span.start == self.cur().span.end)
    }

    /// Whether the next token, on the line of the last one, begins a value:
    /// what follows the `?` of a ternary `a ? 1 : 2`.
    fn starts_a_value_on_this_line(&self) -> bool {
        !self.cur().had_newline
            && matches!(
                self.kind(),
                TokenKind::IntLit(_)
                    | TokenKind::FloatLit(_)
                    | TokenKind::DecimalLit(_)
                    | TokenKind::StringLit(_)
                    | TokenKind::InterpStart
                    | TokenKind::True
                    | TokenKind::False
                    | TokenKind::Ident(_)
            )
    }

    /// `-5.abs()` is `-(5.abs())`: the minus applies to the result of the
    /// call, which is rarely what is meant. Reported when no parentheses stand
    /// between the minus and a number or path that the call or field is on.
    fn report_minus_before_a_call(&mut self, minus: Span, operand: &Expr) {
        let mut root = operand;
        let mut calls = false;
        loop {
            match root {
                Expr::MethodCall { receiver, .. } => {
                    calls = true;
                    root = receiver;
                }
                Expr::Field { base, .. } => {
                    calls = true;
                    root = base;
                }
                _ => break,
            }
        }
        if !calls
            || !matches!(
                root,
                Expr::Int(..) | Expr::Float(..) | Expr::Decimal(..) | Expr::Path(..)
            )
        {
            return;
        }
        let between = Span::new(minus.file_id, minus.end, operand.span().start);
        if self.text_of(between).is_some_and(|gap| gap.contains('(')) {
            return;
        }
        let whole = self.text_of(operand.span()).map(str::to_string);
        let head = self.text_of(root.span()).map(str::to_string);
        let help = match (whole, head) {
            (Some(whole), Some(head)) => {
                let rest = whole.strip_prefix(head.as_str()).unwrap_or("");
                format!("write `(-{head}){rest}` or `-({whole})`")
            }
            _ => "write the number in parentheses, `(-5).abs()`, or the call, `-(5.abs())`"
                .to_string(),
        };
        self.report(
            Diagnostic::error(
                "parser",
                "a minus in front of a method call applies to the result of the call",
                minus.merge(operand.span()),
            )
            .with_help(help),
        );
    }

    /// `condition ? a : b`, reported once and consumed.
    fn reject_ternary(&mut self, condition: Expr) -> Expr {
        let then_value = self.parse_expr_bp(1);
        let colon = self.eat(&TokenKind::Colon);
        let else_value = if colon {
            Some(self.parse_expr_bp(1))
        } else {
            None
        };
        let span = condition.span().merge(self.prev_span());
        let text =
            |parser: &Self, expr: &Expr| parser.text_of(expr.span()).unwrap_or("...").to_string();
        let written = format!(
            "if {} {{ {} }} else {{ {} }}",
            text(self, &condition),
            text(self, &then_value),
            else_value
                .as_ref()
                .map_or("...".to_string(), |value| text(self, value))
        );
        self.report(
            Diagnostic::error("parser", "`a ? b : c` is not used in RustScript", span)
                .with_help(format!("write `{written}`")),
        );
        Expr::Unit(span)
    }

    /// `t.0`, reported once.
    fn reject_tuple_index(&mut self, tuple: &Expr) {
        let index = self.advance().span;
        let text = self.text_of(tuple.span()).unwrap_or("t").to_string();
        self.report(
            Diagnostic::error(
                "parser",
                "a tuple has no numbered fields",
                tuple.span().merge(index),
            )
            .with_help(format!("take a tuple apart with `let (a, b) = {text}`")),
        );
    }

    /// `a === b` and `a !== b`, reported once.
    fn report_triple_comparison(&mut self, op: BinOp, span: Span) {
        let (wrong, right) = match op {
            BinOp::Eq => ("===", "=="),
            _ => ("!==", "!="),
        };
        let written = self
            .text_of(span)
            .map(|text| text.replacen(wrong, right, 1))
            .unwrap_or_else(|| format!("a {right} b"));
        self.report(
            Diagnostic::error(
                "parser",
                format!("`{wrong}` is not used in RustScript"),
                span,
            )
            .with_help(format!("write `{written}`")),
        );
    }

    /// `(x) => x + 1`, reported once and consumed.
    fn reject_arrow_closure(&mut self, start: Span) -> Expr {
        let params = self
            .text_of(start.merge(self.prev_span()))
            .map(str::to_string);
        self.advance();
        let body = if self.kind() == &TokenKind::LBrace {
            let block = self.parse_block();
            Expr::Block(block)
        } else {
            self.parse_expr()
        };
        let span = start.merge(self.prev_span());
        let body_text = self.text_of(body.span()).map(str::to_string);
        let written = match (params, body_text) {
            (Some(params), Some(body)) => {
                let body = body
                    .strip_prefix('{')
                    .and_then(|inner| inner.strip_suffix('}'))
                    .map_or(body.clone(), |inner| inner.trim().to_string());
                format!("fn{params} {{ {body} }}")
            }
            _ => "fn(x) { ... }".to_string(),
        };
        self.report(
            Diagnostic::error(
                "parser",
                "`(x) => body` is not a closure in RustScript",
                span,
            )
            .with_help(format!("a closure is written `{written}`")),
        );
        Expr::Unit(span)
    }

    fn parse_let_stmt(&mut self) -> Stmt {
        let start = self.expect(&TokenKind::Let);
        if self.eat(&TokenKind::Mut) {
            self.report(
                Diagnostic::error(
                    "parser",
                    "`let mut` is not used in RustScript",
                    start.merge(self.prev_span()),
                )
                .with_help("use `var name = ...` for mutable local variables instead of `let mut`"),
            );
        }
        let pattern = self.parse_pattern();
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type())
        } else {
            None
        };
        self.expect(&TokenKind::Eq);
        let value = self.parse_expr();
        let else_block = if self.eat(&TokenKind::Else) {
            Some(self.parse_block())
        } else {
            None
        };
        self.eat_semi();
        Stmt::Let {
            pattern,
            ty,
            value,
            else_block,
            span: start.merge(self.prev_span()),
        }
    }

    fn parse_var_stmt(&mut self) -> Stmt {
        let start = self.expect(&TokenKind::Var);
        let (name, _) = self.expect_ident("variable name");
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type())
        } else {
            None
        };
        self.expect(&TokenKind::Eq);
        let value = self.parse_expr();
        self.eat_semi();
        Stmt::Var {
            name,
            ty,
            value,
            span: start.merge(self.prev_span()),
        }
    }

    // --- Expressions (Pratt Parser) ---

    fn parse_expr(&mut self) -> Expr {
        self.parse_expr_bp(0)
    }

    fn parse_expr_no_struct(&mut self) -> Expr {
        let prev = self.allow_struct_lit;
        self.allow_struct_lit = false;
        let expr = self.parse_expr_bp(0);
        self.allow_struct_lit = prev;
        expr
    }

    fn parse_expr_bp(&mut self, min_bp: u8) -> Expr {
        let mut lhs = self.parse_prefix();

        loop {
            // Postfix operators (`?`, `.field`, `?.field`, `.method<T>(...)`, `[idx]`, `(args)`)
            match self.kind() {
                TokenKind::Question => {
                    let q_span = self.advance().span;
                    if self.starts_a_value_on_this_line() {
                        lhs = self.reject_ternary(lhs);
                        continue;
                    }
                    let span = lhs.span().merge(q_span);
                    lhs = Expr::Try(Box::new(lhs), span);
                    continue;
                }
                TokenKind::Dot | TokenKind::QuestionDot => {
                    let optional = self.kind() == &TokenKind::QuestionDot;
                    self.advance();
                    if let TokenKind::IntLit(_) = self.kind() {
                        self.reject_tuple_index(&lhs);
                        continue;
                    }
                    let (member, m_span) = self.expect_ident("field or method name");
                    let type_args = self.try_parse_call_type_args();
                    if !type_args.is_empty() || self.kind() == &TokenKind::LParen {
                        let args = self.parse_call_args();
                        let span = lhs.span().merge(self.prev_span());
                        lhs = Expr::MethodCall {
                            receiver: Box::new(lhs),
                            method: member,
                            optional,
                            type_args,
                            args,
                            span,
                        };
                    } else {
                        let span = lhs.span().merge(m_span);
                        lhs = Expr::Field {
                            base: Box::new(lhs),
                            field: member,
                            optional,
                            span,
                        };
                    }
                    continue;
                }
                TokenKind::LBracket if !self.cur().had_newline => {
                    self.advance();
                    let prev = self.allow_struct_lit;
                    self.allow_struct_lit = true;
                    let idx = self.parse_expr();
                    self.allow_struct_lit = prev;
                    let end = self.expect(&TokenKind::RBracket);
                    let span = lhs.span().merge(end);
                    lhs = Expr::Index {
                        base: Box::new(lhs),
                        index: Box::new(idx),
                        span,
                    };
                    continue;
                }
                TokenKind::LParen if !self.cur().had_newline => {
                    let args = self.parse_call_args();
                    let span = lhs.span().merge(self.prev_span());
                    lhs = Expr::Call {
                        callee: Box::new(lhs),
                        type_args: Vec::new(),
                        args,
                        span,
                    };
                    continue;
                }
                TokenKind::Ident(word)
                    if word == "as"
                        && !self.cur().had_newline
                        && matches!(self.peek_kind(1), TokenKind::Ident(_)) =>
                {
                    let as_span = self.advance().span;
                    let (target, target_span) = self.expect_ident("type name");
                    self.report(
                        Diagnostic::error(
                            "parser",
                            "`as` casts are not used in RustScript",
                            as_span.merge(target_span),
                        )
                        .with_help(cast_help(&lhs, &target)),
                    );
                    continue;
                }
                TokenKind::Bang
                    if !self.cur().had_newline
                        && matches!(lhs, Expr::Ident(_, _))
                        && self.peek_kind(1) == &TokenKind::LParen =>
                {
                    let bang_span = self.advance().span;
                    if let Expr::Ident(ref name, _) = lhs {
                        self.report(
                            Diagnostic::error(
                                "parser",
                                format!("`{name}!(...)` macro syntax is not used in RustScript"),
                                bang_span,
                            )
                            .with_help(macro_help(name)),
                        );
                    }
                    let args = self.parse_call_args();
                    let span = lhs.span().merge(self.prev_span());
                    lhs = Expr::Call {
                        callee: Box::new(lhs),
                        type_args: Vec::new(),
                        args,
                        span,
                    };
                    continue;
                }
                _ => {}
            }

            // Speculative generic call on an identifier/path: `foo<T>(...)`
            if !self.cur().had_newline
                && matches!(lhs, Expr::Ident(_, _) | Expr::Path(_, _))
                && self.kind() == &TokenKind::Lt
            {
                let type_args = self.try_parse_call_type_args();
                if !type_args.is_empty() {
                    let args = self.parse_call_args();
                    let span = lhs.span().merge(self.prev_span());
                    lhs = Expr::Call {
                        callee: Box::new(lhs),
                        type_args,
                        args,
                        span,
                    };
                    continue;
                }
            }

            // Do not treat `<tag` on a new line as binary `<` comparison
            if self.cur().had_newline
                && self.kind() == &TokenKind::Lt
                && matches!(self.peek_kind(1), TokenKind::Ident(_))
            {
                break;
            }

            if self.kind() == &TokenKind::DotDot {
                if RANGE_LEFT_BP < min_bp {
                    break;
                }
                lhs = self.parse_range(lhs);
                continue;
            }

            // Binary infix operators
            let Some((op, l_bp, r_bp)) = self.infix_bp() else {
                break;
            };
            if l_bp < min_bp {
                break;
            }
            let mut op_span = self.advance().span;
            if matches!(op, BinOp::Shl | BinOp::Shr) {
                op_span = op_span.merge(self.advance().span);
            }
            let triple = matches!(op, BinOp::Eq | BinOp::NotEq)
                && self.kind() == &TokenKind::Eq
                && self.cur().span.start == op_span.end;
            if triple {
                self.advance();
            }
            let rhs = self.parse_expr_bp(r_bp);
            let span = lhs.span().merge(rhs.span());
            if triple {
                self.report_triple_comparison(op, span);
            }
            lhs = Expr::Binary {
                op,
                lhs: Box::new(lhs),
                rhs: Box::new(rhs),
                span,
            };
        }

        lhs
    }

    /// `start..end` behind an already parsed `start`. What RustScript leaves
    /// out on purpose (`..=`, a missing end, a second `..` as a step) is
    /// reported once and consumed, so the loop body behind it still parses.
    fn parse_range(&mut self, start: Expr) -> Expr {
        let dots = self.advance().span;
        if matches!(start, Expr::Range { .. }) {
            self.report(
                Diagnostic::error("parser", "a range has no step", dots).with_help(
                    "a range counts up by one from `start` to `end`: compute other values inside the loop, `for i in 0..n { let value = first + i * step ... }`",
                ),
            );
        }
        if self.kind() == &TokenKind::Eq {
            let equals = self.advance().span;
            self.report(
                Diagnostic::error(
                    "parser",
                    "`..=` is not used in RustScript",
                    dots.merge(equals),
                )
                .with_help(
                    "the end of a range is not included: write `start..end + 1` instead of `start..=end`",
                ),
            );
        }
        if self.range_end_is_missing() {
            self.report(
                Diagnostic::error("parser", "a range needs an end", dots).with_help(
                    "write both ends, `start..end` (the end is not included): `0..items.len()` covers every index of a list",
                ),
            );
            let span = start.span().merge(dots);
            return Expr::Range {
                start: Box::new(start),
                end: Box::new(Expr::Unit(dots)),
                span,
            };
        }
        let end = self.parse_expr_bp(RANGE_RIGHT_BP);
        let span = start.span().merge(end.span());
        Expr::Range {
            start: Box::new(start),
            end: Box::new(end),
            span,
        }
    }

    /// In `for i in 0.. {` the `{` opens the loop body, it is not the end of
    /// the range.
    fn range_end_is_missing(&self) -> bool {
        self.cur().had_newline
            || matches!(
                self.kind(),
                TokenKind::RBrace
                    | TokenKind::RParen
                    | TokenKind::RBracket
                    | TokenKind::Comma
                    | TokenKind::Semi
                    | TokenKind::FatArrow
                    | TokenKind::ExprEnd
                    | TokenKind::Eof
            )
            || (self.kind() == &TokenKind::LBrace && !self.allow_struct_lit)
    }

    /// `..end` where an expression starts: reported once, and the end is
    /// consumed with it.
    /// The parameters and the body of a Rust closure `|x| x + 1` behind its
    /// first `|` (or its `||`), consumed after the one error, so that the
    /// `|` of the parameters is not read as a bit operator.
    fn skip_rust_closure(&mut self, opening: Span) -> Expr {
        if self.tokens[self.pos.saturating_sub(1)].kind == TokenKind::Pipe {
            while !self.cur().had_newline
                && !matches!(
                    self.kind(),
                    TokenKind::Pipe | TokenKind::RParen | TokenKind::LBrace | TokenKind::Eof
                )
            {
                self.advance();
            }
            if !self.eat(&TokenKind::Pipe) {
                return Expr::Unit(opening);
            }
        }
        if !self.range_end_is_missing() {
            self.parse_expr();
        }
        Expr::Unit(opening.merge(self.prev_span()))
    }

    fn reject_range_without_start(&mut self) -> Expr {
        let dots = self.advance().span;
        self.eat(&TokenKind::Eq);
        self.report(
            Diagnostic::error("parser", "a range needs a start", dots).with_help(
                "write both ends, `start..end` (the end is not included): `0..n` counts from 0 to n - 1",
            ),
        );
        if !self.range_end_is_missing() {
            self.parse_expr_bp(RANGE_RIGHT_BP);
        }
        Expr::Unit(dots)
    }

    /// The binding powers follow Rust: `* / %`, then `+ -`, then `<< >>`,
    /// `&`, `^`, `|`, the comparisons, `&&`, `||` and `??`.
    fn infix_bp(&self) -> Option<(BinOp, u8, u8)> {
        match self.kind() {
            // Right-associative so `a ?? b ?? default` groups as `a ?? (b ?? default)`
            TokenKind::QuestionQuestion => Some((BinOp::NullCoalesce, 2, 1)),
            TokenKind::PipePipe => Some((BinOp::Or, 3, 4)),
            TokenKind::AmpAmp => Some((BinOp::And, 5, 6)),
            TokenKind::EqEq => Some((BinOp::Eq, 7, 8)),
            TokenKind::BangEq => Some((BinOp::NotEq, 7, 8)),
            // `x <<= n` and `x >>= n` are assignments, left to the statement.
            TokenKind::Lt if self.joined_with_next(&TokenKind::LtEq) => None,
            TokenKind::Gt if self.joined_with_next(&TokenKind::GtEq) => None,
            TokenKind::Lt if self.joined_with_next(&TokenKind::Lt) => Some((BinOp::Shl, 19, 20)),
            TokenKind::Gt if self.joined_with_next(&TokenKind::Gt) => Some((BinOp::Shr, 19, 20)),
            TokenKind::Lt => Some((BinOp::Lt, 9, 10)),
            TokenKind::LtEq => Some((BinOp::LtEq, 9, 10)),
            TokenKind::Gt => Some((BinOp::Gt, 9, 10)),
            TokenKind::GtEq => Some((BinOp::GtEq, 9, 10)),
            TokenKind::Pipe => Some((BinOp::BitOr, 13, 14)),
            TokenKind::Caret => Some((BinOp::BitXor, 15, 16)),
            TokenKind::Amp => Some((BinOp::BitAnd, 17, 18)),
            TokenKind::Plus => Some((BinOp::Add, 21, 22)),
            TokenKind::Minus => Some((BinOp::Sub, 21, 22)),
            TokenKind::Star => Some((BinOp::Mul, 23, 24)),
            TokenKind::Slash => Some((BinOp::Div, 23, 24)),
            TokenKind::Percent => Some((BinOp::Rem, 23, 24)),
            _ => None,
        }
    }

    /// Speculatively parses `<T1, T2>` ONLY when immediately followed by `(`.
    fn try_parse_call_type_args(&mut self) -> Vec<TypeExpr> {
        let checkpoint = self.pos;
        let diag_len = self.diagnostics.len();

        // Also support Rust `::<T>` gracefully just in case
        let had_turbofish = self.eat(&TokenKind::ColonColon);
        if !self.eat(&TokenKind::Lt) {
            self.pos = checkpoint;
            return Vec::new();
        }

        let mut args = Vec::new();
        while self.kind() != &TokenKind::Gt && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            args.push(self.parse_type());
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_token_if_stuck(before);
        }

        if self.eat(&TokenKind::Gt)
            && !args.is_empty()
            && self.diagnostics.len() == diag_len
            && (had_turbofish || self.kind() == &TokenKind::LParen)
        {
            if had_turbofish {
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "`::` is not written before the type of a call",
                        self.tokens[checkpoint].span,
                    )
                    .with_help("remove the `::`: `value.method<Type>(...)`"),
                );
            }
            args
        } else {
            self.pos = checkpoint;
            self.diagnostics.truncate(diag_len);
            Vec::new()
        }
    }

    fn parse_call_args(&mut self) -> Vec<CallArg> {
        self.expect(&TokenKind::LParen);
        let prev = self.allow_struct_lit;
        self.allow_struct_lit = true;

        let mut args = Vec::new();
        while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            let a_start = self.cur().span;
            let label = if let TokenKind::Ident(name) = self.kind().clone() {
                if self.peek_kind(1) == &TokenKind::Colon {
                    self.advance();
                    self.advance();
                    Some(name)
                } else {
                    None
                }
            } else {
                None
            };
            let value = self.parse_expr();
            args.push(CallArg {
                label,
                value,
                span: a_start.merge(self.prev_span()),
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_token_if_stuck(before);
        }

        self.allow_struct_lit = prev;
        self.require_comma_before_the_closing_line("the arguments of a call", !args.is_empty());
        self.expect(&TokenKind::RParen);
        args
    }

    fn parse_prefix(&mut self) -> Expr {
        match self.kind().clone() {
            TokenKind::IntLit(v) => Expr::Int(v, self.advance().span),
            TokenKind::FloatLit(v) => Expr::Float(v, self.advance().span),
            TokenKind::DecimalLit(s) => Expr::Decimal(s, self.advance().span),
            TokenKind::True => Expr::Bool(true, self.advance().span),
            TokenKind::False => Expr::Bool(false, self.advance().span),
            TokenKind::StringLit(s) => Expr::String(s, self.advance().span),
            TokenKind::InterpStart => self.parse_interpolated_string(),
            TokenKind::SelfKw => Expr::SelfVal(self.advance().span),
            TokenKind::Minus => {
                let start = self.advance().span;
                let expr = self.parse_expr_bp(UNARY_BP);
                self.report_minus_before_a_call(start, &expr);
                let span = start.merge(self.prev_span());
                Expr::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(expr),
                    span,
                }
            }
            TokenKind::Bang => {
                let start = self.advance().span;
                let expr = self.parse_expr_bp(UNARY_BP);
                let span = start.merge(self.prev_span());
                Expr::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(expr),
                    span,
                }
            }
            TokenKind::LParen => {
                let start = self.advance().span;
                let prev = self.allow_struct_lit;
                self.allow_struct_lit = true;
                if self.eat(&TokenKind::RParen) {
                    self.allow_struct_lit = prev;
                    return Expr::Unit(start.merge(self.prev_span()));
                }
                let first = self.parse_expr();
                if self.kind() == &TokenKind::RParen && self.peek_kind(1) == &TokenKind::FatArrow {
                    self.allow_struct_lit = prev;
                    self.expect(&TokenKind::RParen);
                    return self.reject_arrow_closure(start);
                }
                if self.eat(&TokenKind::Comma) {
                    let mut elems = vec![first];
                    while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
                        let before = self.pos;
                        elems.push(self.parse_expr());
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        self.skip_token_if_stuck(before);
                    }
                    self.allow_struct_lit = prev;
                    let end = self.expect(&TokenKind::RParen);
                    if self.kind() == &TokenKind::FatArrow {
                        return self.reject_arrow_closure(start);
                    }
                    if elems.len() == 1 {
                        self.report(
                            Diagnostic::error(
                                "spelling",
                                "a tuple has two or more elements",
                                start.merge(end),
                            )
                            .with_help("write the value without the parentheses and the comma"),
                        );
                        return elems.remove(0);
                    }
                    Expr::Tuple(elems, start.merge(end))
                } else {
                    self.allow_struct_lit = prev;
                    self.expect(&TokenKind::RParen);
                    first
                }
            }
            TokenKind::LBracket => {
                let start = self.advance().span;
                let prev = self.allow_struct_lit;
                self.allow_struct_lit = true;
                let mut elems = Vec::new();
                while self.kind() != &TokenKind::RBracket && self.kind() != &TokenKind::Eof {
                    let before = self.pos;
                    elems.push(self.parse_expr());
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    self.skip_token_if_stuck(before);
                }
                self.allow_struct_lit = prev;
                self.require_comma_before_the_closing_line("a list", !elems.is_empty());
                let end = self.expect(&TokenKind::RBracket);
                Expr::List(elems, start.merge(end))
            }
            TokenKind::LBrace => self.parse_brace_expr(),
            TokenKind::If => self.parse_if_expr(),
            TokenKind::For => self.parse_for_expr(),
            TokenKind::Match => self.parse_match_expr(),
            TokenKind::Fn => self.parse_closure_expr(),
            TokenKind::Mock => self.parse_mock_expr(),
            TokenKind::Lt if self.tag_name_follows() => self
                .parse_html_element()
                .map(Expr::Html)
                .unwrap_or_else(|| Expr::Unit(self.prev_span())),
            TokenKind::Return => {
                let start = self.advance().span;
                let val = if self.cur().had_newline
                    || matches!(
                        self.kind(),
                        TokenKind::RBrace
                            | TokenKind::ExprEnd
                            | TokenKind::Semi
                            | TokenKind::Comma
                            | TokenKind::RParen
                            | TokenKind::Eof
                    ) {
                    None
                } else {
                    Some(Box::new(self.parse_expr()))
                };
                let span = val.as_ref().map(|e| start.merge(e.span())).unwrap_or(start);
                Expr::Return(val, span)
            }
            TokenKind::Break => Expr::Break(self.advance().span),
            TokenKind::Continue => Expr::Continue(self.advance().span),
            TokenKind::DotDot => self.reject_range_without_start(),
            TokenKind::Amp => {
                self.report_borrow();
                self.parse_expr_bp(UNARY_BP)
            }
            TokenKind::Pipe | TokenKind::PipePipe => {
                let sp = self.advance().span;
                self.report(
                    Diagnostic::error(
                        "parser",
                        "Rust-style `|x| ...` closures are not used in RustScript",
                        sp,
                    )
                    .with_help("write closures as `fn(x) { ... }` instead of `|x| ...`"),
                );
                self.skip_rust_closure(sp)
            }
            TokenKind::Ident(name) if name == "while" => self.reject_while(),
            TokenKind::Ident(name)
                if name == "loop"
                    && self.allow_struct_lit
                    && self.peek_kind(1) == &TokenKind::LBrace =>
            {
                self.reject_loop()
            }
            TokenKind::Ident(_) => self.parse_ident_or_path_or_struct_lit(),
            _ => {
                let cur = self.cur().clone();
                self.report(Diagnostic::error(
                    "parser",
                    format!("expected expression, found {}", cur.kind.describe()),
                    cur.span,
                ));
                self.advance();
                Expr::Unit(cur.span)
            }
        }
    }

    fn parse_interpolated_string(&mut self) -> Expr {
        let start = self.expect(&TokenKind::InterpStart);
        let prev = self.allow_struct_lit;
        self.allow_struct_lit = true;
        let mut parts = Vec::new();
        while self.kind() != &TokenKind::InterpEnd && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            match self.kind().clone() {
                TokenKind::StringSegment(s) => {
                    self.advance();
                    parts.push(InterpPart::Literal(s));
                }
                TokenKind::ExprStart => {
                    self.advance();
                    let expr = self.parse_expr();
                    self.expect(&TokenKind::ExprEnd);
                    parts.push(InterpPart::Expr(expr));
                }
                _ => {
                    let cur = self.cur().clone();
                    self.report(Diagnostic::error(
                        "parser",
                        format!(
                            "unexpected token {} inside interpolated string",
                            cur.kind.describe()
                        ),
                        cur.span,
                    ));
                    self.advance();
                }
            }
            self.skip_token_if_stuck(before);
        }
        self.allow_struct_lit = prev;
        let end = self.expect(&TokenKind::InterpEnd);
        Expr::Interpolated(parts, start.merge(end))
    }

    fn parse_ident_or_path_or_struct_lit(&mut self) -> Expr {
        let (first, start) = self.expect_ident("identifier");
        let mut path = vec![first];
        while self.peek_kind(0) == &TokenKind::ColonColon
            && matches!(self.peek_kind(1), TokenKind::Ident(_))
        {
            self.advance();
            let (seg, _) = self.expect_ident("path segment");
            path.push(seg);
        }

        // Check for Struct Literal: `Degree { ... }` or `OrderStatus::Paid { ... }`
        // Only when `allow_struct_lit` is true AND the first token after `{` looks like a struct literal
        // (`...`, `}`, or `ident :` / `ident ,` / `ident }`) AND the type/variant starts uppercase!
        let starts_upper = path
            .last()
            .and_then(|s| s.chars().next())
            .is_some_and(|c| c.is_ascii_uppercase());

        if self.allow_struct_lit && starts_upper {
            let checkpoint = self.pos;
            let diag_len = self.diagnostics.len();
            let mut type_args = Vec::new();
            if self.eat(&TokenKind::Lt) {
                while self.kind() != &TokenKind::Gt && self.kind() != &TokenKind::Eof {
                    let before = self.pos;
                    type_args.push(self.parse_type());
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    self.skip_token_if_stuck(before);
                }
                if !self.eat(&TokenKind::Gt) {
                    self.pos = checkpoint;
                    self.diagnostics.truncate(diag_len);
                    type_args.clear();
                }
            }

            if self.kind() == &TokenKind::LBrace && self.looks_like_struct_body() {
                return self.parse_struct_lit(path, type_args, start);
            } else if !type_args.is_empty() {
                self.pos = checkpoint;
                self.diagnostics.truncate(diag_len);
            }
        }

        let span = start.merge(self.prev_span());
        if path.len() == 1 {
            Expr::Ident(path.pop().unwrap(), span)
        } else {
            Expr::Path(path, span)
        }
    }

    fn looks_like_struct_body(&self) -> bool {
        match self.peek_kind(1) {
            TokenKind::RBrace | TokenKind::DotDotDot => true,
            TokenKind::Ident(_) => matches!(
                self.peek_kind(2),
                TokenKind::Colon | TokenKind::Comma | TokenKind::RBrace
            ),
            _ => false,
        }
    }

    fn parse_struct_lit(
        &mut self,
        path: Vec<String>,
        type_args: Vec<TypeExpr>,
        start: Span,
    ) -> Expr {
        self.expect(&TokenKind::LBrace);
        let mut spread = None;
        let mut fields = Vec::new();

        if self.eat(&TokenKind::DotDotDot) {
            spread = Some(Box::new(self.parse_expr()));
            self.eat(&TokenKind::Comma);
        }

        while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            if self.kind() == &TokenKind::DotDotDot {
                let dots = self.advance().span;
                let name = path.join("::");
                let first = fields
                    .first()
                    .map_or("field", |field: &StructInitField| &field.name);
                self.report(
                    Diagnostic::error("spelling", "the spread comes first in a struct value", dots)
                        .with_help(format!(
                            "write `{name} {{ ...base, {first}: ... }}`: the fields behind `...` replace those of the copied value"
                        )),
                );
                spread = Some(Box::new(self.parse_expr()));
                self.eat(&TokenKind::Comma);
                continue;
            }
            let f_start = self.cur().span;
            let (f_name, f_span) = self.expect_ident("field name");
            let value = if self.eat(&TokenKind::Colon) {
                self.parse_expr()
            } else {
                if matches!(self.kind(), TokenKind::Comma | TokenKind::RBrace) {
                    self.report(
                        Diagnostic::error(
                            "spelling",
                            "a field of a struct value is written with its value",
                            f_span,
                        )
                        .with_help(format!("write `{f_name}: {f_name}`")),
                    );
                }
                Expr::Ident(f_name.clone(), f_span)
            };
            fields.push(StructInitField {
                name: f_name,
                value,
                span: f_start.merge(self.prev_span()),
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_token_if_stuck(before);
        }

        let end = self.expect(&TokenKind::RBrace);
        Expr::StructLit {
            path,
            type_args,
            spread,
            fields,
            span: start.merge(end),
        }
    }

    /// Disambiguates Map literals (`{"en": "Bachelor"}`) from Block expressions (`{ let x = 1; x }`).
    /// Note: empty `{}` parses as `Block { stmts: [], tail: None }` and is also accepted as an empty `Map` by `typeck`!
    fn parse_brace_expr(&mut self) -> Expr {
        if !matches!(
            self.peek_kind(1),
            TokenKind::Let
                | TokenKind::Var
                | TokenKind::Return
                | TokenKind::For
                | TokenKind::If
                | TokenKind::Match
                | TokenKind::RBrace
        ) {
            // Speculatively check if `<expr> :` starts a Map literal
            let checkpoint = self.pos;
            let diag_len = self.diagnostics.len();
            let start = self.expect(&TokenKind::LBrace);
            let prev = self.allow_struct_lit;
            self.allow_struct_lit = true;
            let first_key = self.parse_expr();
            if self.diagnostics.len() == diag_len && self.eat(&TokenKind::Colon) {
                let first_val = self.parse_expr();
                let mut entries = vec![(first_key, first_val)];
                if self.eat(&TokenKind::Comma) {
                    while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
                        let before = self.pos;
                        let k = self.parse_expr();
                        self.expect(&TokenKind::Colon);
                        let v = self.parse_expr();
                        entries.push((k, v));
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        self.skip_token_if_stuck(before);
                    }
                }
                self.allow_struct_lit = prev;
                self.require_comma_before_the_closing_line("a map", true);
                let end = self.expect(&TokenKind::RBrace);
                return Expr::Map(entries, start.merge(end));
            }
            self.allow_struct_lit = prev;
            self.pos = checkpoint;
            self.diagnostics.truncate(diag_len);
        }

        Expr::Block(self.parse_block())
    }

    fn parse_if_expr(&mut self) -> Expr {
        let start = self.expect(&TokenKind::If);
        let cond = if self.kind() == &TokenKind::Let {
            self.reject_if_let()
        } else {
            if self.parentheses_span_to_the_body() {
                let paren = self.cur().span;
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "the condition of `if` is written without parentheses",
                        paren,
                    )
                    .with_help(
                        "remove the parentheses around the condition: `if count > 1 { ... }`",
                    ),
                );
            }
            self.parse_expr_no_struct()
        };
        let then_branch = self.parse_block();
        let else_start = self.cur().span;
        let else_branch = if self.eat(&TokenKind::Else) {
            if self.kind() == &TokenKind::If {
                Some(Box::new(self.parse_if_expr()))
            } else {
                let block = self.parse_block();
                if block.stmts.is_empty() && block.tail.is_none() && then_branch.tail.is_none() {
                    self.report(
                        Diagnostic::error(
                            "spelling",
                            "an empty `else` does nothing",
                            else_start.merge(block.span),
                        )
                        .with_help("remove the `else {}`")
                        .with_fix(self.with_spaces_before(else_start.merge(block.span)), ""),
                    );
                    None
                } else {
                    Some(Box::new(Expr::Block(block)))
                }
            }
        } else {
            None
        };
        let end = else_branch
            .as_ref()
            .map(|e| e.span())
            .unwrap_or(then_branch.span);
        Expr::If {
            cond: Box::new(cond),
            then_branch,
            else_branch,
            span: start.merge(end),
        }
    }

    /// Rust's `if let PATTERN = VALUE` is what models and Rust programmers
    /// reach for first. It is reported once, with the RustScript way to write
    /// it, and the whole condition is consumed so that the block behind it is
    /// still parsed instead of setting off a chain of unrelated errors.
    fn reject_if_let(&mut self) -> Expr {
        let let_span = self.advance().span;
        self.report(
            Diagnostic::error("parser", "`if let` is not used in RustScript", let_span).with_help(
                "unwrap with `let Some(x) = value else { return ... }` and carry on below it, or branch with `match value { Some(x) => ..., None => ... }`",
            ),
        );
        self.parse_pattern();
        self.expect(&TokenKind::Eq);
        self.parse_expr_no_struct()
    }

    /// Rust's `while CONDITION { ... }` and `while let PATTERN = VALUE { ... }`.
    /// RustScript has one loop, `for`. The condition and the body are
    /// consumed so that the one error names the loop to write instead and
    /// nothing behind it is misread.
    fn reject_while(&mut self) -> Expr {
        let start = self.advance().span;
        self.report(
            Diagnostic::error("parser", "`while` is not used in RustScript", start)
                .with_help(ONLY_LOOP_HELP),
        );
        if self.eat(&TokenKind::Let) {
            self.parse_pattern();
            self.expect(&TokenKind::Eq);
        }
        let condition_follows = !matches!(
            self.kind(),
            TokenKind::LBrace
                | TokenKind::RBrace
                | TokenKind::RParen
                | TokenKind::RBracket
                | TokenKind::Comma
                | TokenKind::Semi
                | TokenKind::Eof
        );
        if condition_follows {
            self.parse_expr_no_struct();
        }
        if self.kind() == &TokenKind::LBrace {
            self.parse_block();
        }
        self.consumed_loop(start)
    }

    /// What stands in the place of a loop that was reported.
    fn consumed_loop(&self, start: Span) -> Expr {
        let span = start.merge(self.prev_span());
        Expr::Block(Block {
            stmts: Vec::new(),
            tail: None,
            span,
        })
    }

    /// Rust's endless `loop { ... }`, reported and consumed like `while`.
    fn reject_loop(&mut self) -> Expr {
        let start = self.advance().span;
        self.report(
            Diagnostic::error("parser", "`loop` is not used in RustScript", start)
                .with_help(ONLY_LOOP_HELP),
        );
        self.parse_block();
        self.consumed_loop(start)
    }

    fn parse_for_expr(&mut self) -> Expr {
        let start = self.expect(&TokenKind::For);
        let binding = self.parse_pattern();
        self.expect(&TokenKind::In);
        if self.parentheses_span_to_the_body() {
            let paren = self.cur().span;
            self.report(
                Diagnostic::error(
                    "spelling",
                    "the list of a `for` loop is written without parentheses",
                    paren,
                )
                .with_help("remove the parentheses around it: `for i in 0..count { ... }`"),
            );
        }
        let iter = self.parse_expr_no_struct();
        let body = self.parse_block();
        let span = start.merge(body.span);
        Expr::For {
            binding,
            iter: Box::new(iter),
            body,
            span,
        }
    }

    fn parse_match_expr(&mut self) -> Expr {
        let start = self.expect(&TokenKind::Match);
        let scrutinee = self.parse_expr_no_struct();
        self.expect(&TokenKind::LBrace);
        let mut arms = Vec::new();
        while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            let a_start = self.cur().span;
            let pattern = self.parse_pattern();
            let guard = if self.eat(&TokenKind::If) {
                Some(self.parse_expr())
            } else {
                None
            };
            self.expect(&TokenKind::FatArrow);
            let body = self.parse_expr();
            let comma = self.cur().span;
            let has_comma = self.eat(&TokenKind::Comma);
            if has_comma && matches!(body, Expr::Block(_)) {
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "a `match` arm that is a block is not followed by a `,`",
                        comma,
                    )
                    .with_help("remove the `,`")
                    .with_fix(comma, ""),
                );
            } else if !has_comma
                && !matches!(body, Expr::Block(_))
                && !matches!(self.kind(), TokenKind::RBrace | TokenKind::Eof)
                && self.pos != before
            {
                self.report(
                    Diagnostic::error(
                        "spelling",
                        "the arms of a `match` are separated by commas",
                        body.span(),
                    )
                    .with_help("write a `,` at the end of this arm"),
                );
            }
            arms.push(MatchArm {
                pattern,
                guard,
                body,
                span: a_start.merge(self.prev_span()),
            });
            self.skip_token_if_stuck(before);
        }
        let end = self.expect(&TokenKind::RBrace);
        Expr::Match {
            scrutinee: Box::new(scrutinee),
            arms,
            span: start.merge(end),
        }
    }

    fn parse_closure_expr(&mut self) -> Expr {
        let start = self.expect(&TokenKind::Fn);
        self.expect(&TokenKind::LParen);
        let mut params = Vec::new();
        while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            let p_start = self.cur().span;
            let (name, _) = self.expect_ident("closure parameter");
            let ty = if self.eat(&TokenKind::Colon) {
                Some(self.parse_type())
            } else {
                None
            };
            params.push(ClosureParam {
                name,
                ty,
                span: p_start.merge(self.prev_span()),
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            self.skip_token_if_stuck(before);
        }
        self.expect(&TokenKind::RParen);
        let return_type = self.parse_return_type();
        let capabilities = self.parse_capability_annotations();
        let mut body = self.parse_block();
        self.normalise_function_end(return_type.is_some(), true, &mut body);
        let span = start.merge(body.span);
        Expr::Closure {
            params,
            return_type,
            capabilities,
            body,
            span,
        }
    }

    fn parse_mock_expr(&mut self) -> Expr {
        let start = self.expect(&TokenKind::Mock);
        let mut clauses: Vec<(String, Vec<MockArm>, Span)> = Vec::new();

        loop {
            let c_start = self.cur().span;
            let (capability, _) = self.expect_ident("capability name");
            self.expect(&TokenKind::LBrace);
            let mut arms = Vec::new();
            while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
                let before = self.pos;
                let a_start = self.cur().span;
                let (method, _) = self.expect_ident("capability method name");
                let has_type_params = self.kind() == &TokenKind::Lt;
                let _ = self.parse_type_params();
                self.expect(&TokenKind::LParen);
                let mut params = Vec::new();
                while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
                    let before = self.pos;
                    let (p, _) = self.expect_ident("mock parameter");
                    params.push(p);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    self.skip_token_if_stuck(before);
                }
                self.expect(&TokenKind::RParen);
                if let Some(first) = self.parse_requirements().first() {
                    let span = first.span;
                    self.report(
                        Diagnostic::error(
                            "parser",
                            format!(
                                "the conditions of `{method}` come from capability `{capability}`"
                            ),
                            span,
                        )
                        .with_help(
                            "remove the `requires` line from the arm: the conditions are checked before any arm runs",
                        ),
                    );
                }
                if has_type_params {
                    self.report(
                        Diagnostic::error(
                            "parser",
                            "an arm of `mock` has no type parameter",
                            a_start.merge(self.prev_span()),
                        )
                        .with_help(format!(
                            "write `{method}({}) => ...`: the arm answers the call whatever type it asks for",
                            params.join(", ")
                        )),
                    );
                }
                self.expect(&TokenKind::FatArrow);
                let body = self.parse_expr();
                self.eat(&TokenKind::Comma);
                arms.push(MockArm {
                    method,
                    params,
                    body,
                    span: a_start.merge(self.prev_span()),
                });
                self.skip_token_if_stuck(before);
            }
            let c_end = self.expect(&TokenKind::RBrace);
            clauses.push((capability, arms, c_start.merge(c_end)));

            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }

        self.expect(&TokenKind::In);
        let mut current_body = self.parse_block();
        let total_end = current_body.span;
        if let (true, Some(inner)) = (current_body.stmts.is_empty(), current_body.tail.as_deref())
            && let Expr::Mock {
                capability: inner_capability,
                span: inner_span,
                ..
            } = inner
        {
            let mut written: Vec<String> = clauses
                .iter()
                .map(|(capability, _, _)| format!("{capability} {{ ... }}"))
                .collect();
            written.push(format!("{inner_capability} {{ ... }}"));
            let help = format!(
                "write one `mock`: `mock {} in {{ ... }}`",
                written.join(", ")
            );
            let span = *inner_span;
            self.report(
                Diagnostic::error(
                    "spelling",
                    "a `mock` whose body is only another `mock` is written as one `mock` with several clauses",
                    span,
                )
                .with_help(help),
            );
        }

        while let Some((capability, arms, c_span)) = clauses.pop() {
            let span = if clauses.is_empty() {
                start.merge(total_end)
            } else {
                c_span.merge(total_end)
            };
            let mock_expr = Expr::Mock {
                capability,
                arms,
                body: current_body,
                span,
            };
            if clauses.is_empty() {
                return mock_expr;
            }
            current_body = Block {
                stmts: Vec::new(),
                tail: Some(Box::new(mock_expr)),
                span,
            };
        }
        unreachable!()
    }

    // --- `<Html>` Elements ---

    /// `<` starts an `<Html>` element only when a tag name follows directly.
    fn tag_name_follows(&self) -> bool {
        let lt_end = self.cur().span.end;
        matches!(
            self.tokens.get(self.pos + 1),
            Some(next) if matches!(next.kind, TokenKind::Ident(_)) && next.span.start == lt_end
        )
    }

    fn parse_html_element(&mut self) -> Option<HtmlElement> {
        let start = self.expect(&TokenKind::Lt);
        let tag = self.parse_html_name("HTML tag name");
        let mut attrs = Vec::new();

        while !matches!(
            self.kind(),
            TokenKind::Gt | TokenKind::SlashGt | TokenKind::Eof
        ) {
            let before = self.pos;
            let a_start = self.cur().span;
            let attr_name = self.parse_html_name("HTML attribute name");
            let value = if self.eat(&TokenKind::Eq) {
                match self.kind().clone() {
                    TokenKind::StringLit(s) => Expr::String(s, self.advance().span),
                    TokenKind::InterpStart => self.parse_interpolated_string(),
                    TokenKind::ExprStart => {
                        let open = self.advance().span;
                        let prev = self.allow_struct_lit;
                        self.allow_struct_lit = true;
                        let e = self.parse_expr();
                        self.allow_struct_lit = prev;
                        let close = self.expect(&TokenKind::ExprEnd);
                        if let Expr::Bool(value, _) = &e {
                            let (message, help) = if *value {
                                (
                                    format!("`{attr_name}=${{true}}` is written `{attr_name}`"),
                                    format!("write `{attr_name}`"),
                                )
                            } else {
                                (
                                    format!("`{attr_name}=${{false}}` sets nothing"),
                                    format!("leave `{attr_name}` out"),
                                )
                            };
                            let name_start = a_start.start;
                            let fix = if *value {
                                Diagnostic::error("spelling", message, open.merge(close))
                                    .with_help(help)
                                    .with_fix(
                                        Span::new(a_start.file_id, name_start, close.end),
                                        attr_name.clone(),
                                    )
                            } else {
                                Diagnostic::error("spelling", message, open.merge(close))
                                    .with_help(help)
                                    .with_fix(
                                        self.with_spaces_before(Span::new(
                                            a_start.file_id,
                                            name_start,
                                            close.end,
                                        )),
                                        "",
                                    )
                            };
                            self.report(fix);
                        }
                        if let Expr::String(text, _) = &e
                            && !text.contains(['"', '\\', '\n', '$'])
                        {
                            self.report(
                                Diagnostic::error(
                                    "spelling",
                                    format!(
                                        "a text as the value of `{attr_name}` needs no `${{}}`"
                                    ),
                                    open.merge(close),
                                )
                                .with_help(format!("write `{attr_name}=\"{text}\"`")),
                            );
                        }
                        e
                    }
                    _ => {
                        let cur = self.cur().clone();
                        self.report(
                            Diagnostic::error(
                                "parser",
                                format!(
                                    "expected string or `${{...}}` for HTML attribute `{attr_name}`"
                                ),
                                cur.span,
                            )
                            .with_help("wrap attribute values in `\"...\"` or `${expr}`"),
                        );
                        self.advance();
                        Expr::Bool(true, cur.span)
                    }
                }
            } else {
                // Boolean attribute `<input disabled />`
                Expr::Bool(true, self.prev_span())
            };
            attrs.push(HtmlAttr {
                name: attr_name,
                value,
                span: a_start.merge(self.prev_span()),
            });
            self.skip_token_if_stuck(before);
        }

        if self.eat(&TokenKind::SlashGt) {
            return Some(HtmlElement {
                tag,
                attrs,
                children: Vec::new(),
                span: start.merge(self.prev_span()),
            });
        }

        self.expect(&TokenKind::Gt);
        let mut children = Vec::new();
        while self.kind() != &TokenKind::LtSlash && self.kind() != &TokenKind::Eof {
            let before = self.pos;
            match self.kind().clone() {
                TokenKind::Lt => {
                    if let Some(child) = self.parse_html_element() {
                        children.push(HtmlChild::Element(child));
                    }
                }
                TokenKind::StringLit(s) => {
                    let sp = self.advance().span;
                    children.push(HtmlChild::Text(s, sp));
                }
                TokenKind::InterpStart => {
                    let expr = self.parse_interpolated_string();
                    children.push(HtmlChild::Expr(expr));
                }
                TokenKind::ExprStart => {
                    let open = self.advance().span;
                    let prev = self.allow_struct_lit;
                    self.allow_struct_lit = true;
                    let expr = self.parse_expr();
                    self.allow_struct_lit = prev;
                    let close = self.expect(&TokenKind::ExprEnd);
                    if let Expr::String(text, _) = &expr {
                        let help = if text.contains(['"', '\\', '\n', '$']) {
                            "write the text itself between quotes, without `${}`".to_string()
                        } else {
                            format!("write `\"{text}\"`")
                        };
                        self.report(
                            Diagnostic::error(
                                "spelling",
                                "a text as a child needs no `${}`",
                                open.merge(close),
                            )
                            .with_help(help)
                            .with_fix(
                                open.merge(close),
                                self.text_of(expr.span()).unwrap_or_default(),
                            ),
                        );
                    }
                    children.push(HtmlChild::Expr(expr));
                }
                _ => {
                    let cur = self.cur().clone();
                    self.report(
                        Diagnostic::error(
                            "parser",
                            format!(
                                "unexpected {} inside `<{tag}>`; wrap text in quotes `\"...\"` or `${{expr}}`",
                                cur.kind.describe()
                            ),
                            cur.span,
                        )
                        .with_help("use `\"text\"` for static text or `${expr}` for dynamic values inside HTML"),
                    );
                    self.advance();
                }
            }
            self.skip_token_if_stuck(before);
        }

        let close_start = self.expect(&TokenKind::LtSlash);
        let close_tag = self.parse_html_name("closing HTML tag name");
        let end = self.expect(&TokenKind::Gt);
        if children.is_empty() && close_tag == tag {
            let help = if attrs.is_empty() {
                format!("write `<{tag} />`")
            } else {
                format!("write `<{tag} ... />`, with the attributes where the dots are")
            };
            self.report(
                Diagnostic::error(
                    "spelling",
                    "an element without content closes itself",
                    close_start.merge(end),
                )
                .with_help(help),
            );
        }
        if close_tag != tag {
            self.report(
                Diagnostic::error(
                    "parser",
                    format!("mismatched HTML closing tag `</{close_tag}>` for `<{tag}>`"),
                    end,
                )
                .with_expected_found(format!("</{tag}>"), format!("</{close_tag}>")),
            );
        }

        Some(HtmlElement {
            tag,
            attrs,
            children,
            span: start.merge(end),
        })
    }

    fn parse_html_name(&mut self, context: &str) -> String {
        let (mut name, _) = self.expect_ident(context);
        while self.eat(&TokenKind::Minus) {
            let (seg, _) = self.expect_ident(context);
            name.push('-');
            name.push_str(&seg);
        }
        name
    }

    // --- Patterns ---

    fn parse_pattern(&mut self) -> Pattern {
        match self.kind().clone() {
            TokenKind::Ident(s) if s == "_" => Pattern::Wildcard(self.advance().span),
            TokenKind::True => Pattern::Literal(Box::new(Expr::Bool(true, self.advance().span))),
            TokenKind::False => Pattern::Literal(Box::new(Expr::Bool(false, self.advance().span))),
            TokenKind::IntLit(n) => Pattern::Literal(Box::new(Expr::Int(n, self.advance().span))),
            TokenKind::Minus => {
                let start = self.advance().span;
                if let TokenKind::IntLit(n) = self.kind().clone() {
                    let end = self.advance().span;
                    Pattern::Literal(Box::new(Expr::Int(-n, start.merge(end))))
                } else {
                    let cur = self.cur().clone();
                    self.report(Diagnostic::error(
                        "parser",
                        "expected integer literal after `-` in pattern",
                        cur.span,
                    ));
                    Pattern::Wildcard(start)
                }
            }
            TokenKind::StringLit(s) => {
                Pattern::Literal(Box::new(Expr::String(s, self.advance().span)))
            }
            TokenKind::LParen => {
                let start = self.advance().span;
                let mut elems = Vec::new();
                while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
                    let before = self.pos;
                    elems.push(self.parse_pattern());
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    self.skip_token_if_stuck(before);
                }
                let end = self.expect(&TokenKind::RParen);
                if elems.len() == 1 {
                    self.report(
                        Diagnostic::error(
                            "spelling",
                            "a tuple has two or more elements",
                            start.merge(end),
                        )
                        .with_help("write the pattern without the parentheses and the comma"),
                    );
                    return elems.remove(0);
                }
                Pattern::Tuple(elems, start.merge(end))
            }
            TokenKind::LBracket => {
                let start = self.advance().span;
                let mut elements = Vec::new();
                let mut has_rest = false;
                while self.kind() != &TokenKind::RBracket && self.kind() != &TokenKind::Eof {
                    let before = self.pos;
                    if self.kind() == &TokenKind::DotDotDot {
                        let dots = self.cur().span;
                        self.report(
                            Diagnostic::error(
                                "spelling",
                                "the rest of a list pattern is written with two dots",
                                dots,
                            )
                            .with_help("write `..`"),
                        );
                    }
                    if self.eat(&TokenKind::DotDot) || self.eat(&TokenKind::DotDotDot) {
                        has_rest = true;
                        let dots = self.prev_span();
                        if self.eat(&TokenKind::Comma) && self.kind() != &TokenKind::RBracket {
                            self.report(
                                Diagnostic::error(
                                    "parser",
                                    "the rest of a list pattern comes last",
                                    dots,
                                )
                                .with_help(
                                    "a list pattern is matched from the front: write `[first, ..]`, or read the last element by its index, `items[items.len() - 1]`",
                                ),
                            );
                            while self.kind() != &TokenKind::RBracket
                                && self.kind() != &TokenKind::Eof
                            {
                                let before = self.pos;
                                self.parse_pattern();
                                self.eat(&TokenKind::Comma);
                                self.skip_token_if_stuck(before);
                            }
                        }
                        break;
                    }
                    elements.push(self.parse_pattern());
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                    self.skip_token_if_stuck(before);
                }
                let end = self.expect(&TokenKind::RBracket);
                Pattern::List {
                    elements,
                    has_rest,
                    span: start.merge(end),
                }
            }
            TokenKind::Ident(first) => {
                let start = self.advance().span;
                let mut path = vec![first];
                while self.eat(&TokenKind::ColonColon) {
                    let (seg, _) = self.expect_ident("variant path segment");
                    path.push(seg);
                }

                if self.eat(&TokenKind::LParen) {
                    let open = self.prev_span();
                    let mut args = Vec::new();
                    while self.kind() != &TokenKind::RParen && self.kind() != &TokenKind::Eof {
                        let before = self.pos;
                        if self.eat(&TokenKind::DotDot) || self.eat(&TokenKind::DotDotDot) {
                            let dots = self.prev_span();
                            self.report(
                                Diagnostic::error(
                                    "parser",
                                    "`..` cannot stand for the other parts of a variant",
                                    dots,
                                )
                                .with_help(
                                    "write one `_` for every part that is not used, as in `Three(first, _, _)`",
                                ),
                            );
                            args.push(Pattern::Wildcard(dots));
                        } else {
                            args.push(self.parse_pattern());
                        }
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        self.skip_token_if_stuck(before);
                    }
                    let end = self.expect(&TokenKind::RParen);
                    if args.is_empty() {
                        self.report(
                            Diagnostic::error(
                                "spelling",
                                "a variant without data is written without `()`",
                                start.merge(end),
                            )
                            .with_help(format!("write `{}`", path.join("::")))
                            .with_fix(open.merge(end), ""),
                        );
                        return Pattern::Variant {
                            path,
                            kind: VariantPatternKind::Unit,
                            span: start.merge(end),
                        };
                    }
                    Pattern::Variant {
                        path,
                        kind: VariantPatternKind::Tuple(args),
                        span: start.merge(end),
                    }
                } else if self.allow_struct_lit && self.eat(&TokenKind::LBrace) {
                    let mut fields: Vec<FieldPattern> = Vec::new();
                    while self.kind() != &TokenKind::RBrace && self.kind() != &TokenKind::Eof {
                        let before = self.pos;
                        if self.eat(&TokenKind::DotDot) {
                            let dots = self.prev_span();
                            let names: Vec<&str> =
                                fields.iter().map(|field| field.name.as_str()).collect();
                            self.report(
                                Diagnostic::error(
                                    "spelling",
                                    "a struct pattern need not name every field",
                                    dots,
                                )
                                .with_help(format!(
                                    "remove `..`: `{} {{ {} }}`",
                                    path.join("::"),
                                    names.join(", ")
                                ))
                                .with_fix(self.with_comma_and_spaces_before(dots), ""),
                            );
                            self.eat(&TokenKind::Comma);
                            continue;
                        }
                        let f_start = self.cur().span;
                        let (f_name, _) = self.expect_ident("field pattern name");
                        let colon = self.cur().span;
                        let mut pat = if self.eat(&TokenKind::Colon) {
                            Some(self.parse_pattern())
                        } else {
                            None
                        };
                        if let Some(Pattern::Ident(bound, bound_span)) = &pat
                            && *bound == f_name
                        {
                            let message = format!(
                                "a field pattern `{f_name}: {f_name}` is written `{f_name}`"
                            );
                            let help = format!("write `{f_name}`");
                            let span = colon.merge(*bound_span);
                            self.report(
                                Diagnostic::error("spelling", message, span)
                                    .with_help(help)
                                    .with_fix(span, ""),
                            );
                            pat = None;
                        }
                        fields.push(FieldPattern {
                            name: f_name,
                            pattern: pat,
                            span: f_start.merge(self.prev_span()),
                        });
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        self.skip_token_if_stuck(before);
                    }
                    let end = self.expect(&TokenKind::RBrace);
                    Pattern::Variant {
                        path,
                        kind: VariantPatternKind::Struct { fields },
                        span: start.merge(end),
                    }
                } else if path.len() > 1
                    || path[0]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_uppercase())
                {
                    Pattern::Variant {
                        path,
                        kind: VariantPatternKind::Unit,
                        span: start.merge(self.prev_span()),
                    }
                } else {
                    Pattern::Ident(path.pop().unwrap(), start)
                }
            }
            _ => {
                let cur = self.cur().clone();
                self.report(Diagnostic::error(
                    "parser",
                    format!("expected pattern, found {}", cur.kind.describe()),
                    cur.span,
                ));
                self.advance();
                Pattern::Wildcard(cur.span)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_readme_checkout_example_cleanly() {
        let src = r#"
use std/sql::{Sql}
use std/http::{Http, Error}
use std/list

pub struct OrderItem { pub sku: String, pub price: Decimal, pub qty: Int = 1 }

pub enum OrderStatus {
    Paid { receipt_id: String },
    Declined { reason: String },
}

pub fn checkout(cart: List<OrderItem>, user_id: Int) -> Result<OrderStatus, Error> !Sql, !Http {
    let Some(user) = Sql.query_optional("SELECT id, email FROM users WHERE id = ?", [user_id])? else {
        return Ok(OrderStatus::Declined { reason: "Unknown user" })
    }

    let subtotals = for item in cart {
        if item.qty <= 0 { continue }
        item.price * Decimal.from_int(item.qty)
    }

    let charge = Http.post_json("https://pay.internal/charge", {
        "email": user.email,
        "amount": subtotals.sum(),
    })?

    Sql.execute("INSERT INTO receipts (user_id, tx_id) VALUES (?, ?)", [user.id, charge.id])?
    Ok(OrderStatus::Paid { receipt_id: "rcpt_${charge.id}" })
}
"#;
        let (module, diags) = parse_source(0, src);
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:#?}");
        assert_eq!(module.items.len(), 6);
    }

    #[test]
    fn parses_full_spec_degrees_example_with_html_and_mock() {
        let spec = std::fs::read_to_string("../../SPEC.md").expect("SPEC.md exists");
        let marker = "// 1. Database Row Shapes";
        let start = spec
            .find(marker)
            .expect("degrees snippet exists in SPEC.md");
        let rest = &spec[start..];
        let end = rest.find("\n```").expect("closing fence");
        let degrees_src = format!(
            "use std/sql::{{Sql}}\nuse std/http::{{Http, Method, Request, Response, Error}}\n{}",
            &rest[..end]
        );

        let (module, diags) = parse_source(0, &degrees_src);
        assert!(
            diags.is_empty(),
            "SPEC degrees.rsx failed to parse: {diags:#?}"
        );
        assert!(module.items.len() >= 8);
    }
}

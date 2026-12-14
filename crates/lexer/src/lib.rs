//! Lexer for RustScript (`.rsx`), supporting `${expr}` string interpolation,
//! auto-dedented `"""` multiline strings, `Decimal` literals (`19.99d`), and `<Html>` tags.

use rsc_diagnostics::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // Keywords
    Pub,
    Fn,
    Struct,
    Enum,
    Interface,
    Impl,
    Capability,
    Use,
    Let,
    Var,
    If,
    Else,
    For,
    In,
    Continue,
    Break,
    Return,
    Match,
    Test,
    Mock,
    Requires,
    True,
    False,
    SelfKw,
    Mut,
    Const,

    // Identifiers & Literals
    Ident(String),
    IntLit(i64),
    FloatLit(f64),
    /// Exact decimal string without trailing `d`, e.g. `"19.99"`.
    DecimalLit(String),
    StringLit(String),

    // Interpolated string stream: InterpStart [StringSegment | ExprStart <tokens> ExprEnd]* InterpEnd
    InterpStart,
    StringSegment(String),
    ExprStart,
    ExprEnd,
    InterpEnd,

    // Delimiters
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,

    // Punctuation & Operators
    Comma,
    Colon,
    ColonColon,
    Semi,
    Dot,
    DotDot,
    DotDotDot,
    Question,
    QuestionDot,
    QuestionQuestion,
    Arrow,
    FatArrow,
    Eq,
    EqEq,
    Bang,
    BangEq,
    Lt,
    LtEq,
    LtSlash,
    Gt,
    GtEq,
    SlashGt,
    Plus,
    PlusEq,
    Minus,
    MinusEq,
    Star,
    StarEq,
    Slash,
    SlashEq,
    Percent,
    AmpAmp,
    Amp,
    AmpEq,
    PipePipe,
    Pipe,
    PipeEq,
    Caret,
    CaretEq,

    Eof,
}

/// The reserved words, each with its token. The lexer reads a word as a
/// keyword only when it is listed here.
pub const KEYWORDS: &[(&str, TokenKind)] = &[
    ("pub", TokenKind::Pub),
    ("fn", TokenKind::Fn),
    ("struct", TokenKind::Struct),
    ("enum", TokenKind::Enum),
    ("interface", TokenKind::Interface),
    ("impl", TokenKind::Impl),
    ("capability", TokenKind::Capability),
    ("use", TokenKind::Use),
    ("let", TokenKind::Let),
    ("var", TokenKind::Var),
    ("if", TokenKind::If),
    ("else", TokenKind::Else),
    ("for", TokenKind::For),
    ("in", TokenKind::In),
    ("continue", TokenKind::Continue),
    ("break", TokenKind::Break),
    ("return", TokenKind::Return),
    ("match", TokenKind::Match),
    ("test", TokenKind::Test),
    ("mock", TokenKind::Mock),
    ("requires", TokenKind::Requires),
    ("true", TokenKind::True),
    ("false", TokenKind::False),
    ("self", TokenKind::SelfKw),
    ("mut", TokenKind::Mut),
    ("const", TokenKind::Const),
];

impl TokenKind {
    pub fn describe(&self) -> &'static str {
        match self {
            TokenKind::Pub => "`pub`",
            TokenKind::Fn => "`fn`",
            TokenKind::Struct => "`struct`",
            TokenKind::Enum => "`enum`",
            TokenKind::Interface => "`interface`",
            TokenKind::Impl => "`impl`",
            TokenKind::Capability => "`capability`",
            TokenKind::Use => "`use`",
            TokenKind::Let => "`let`",
            TokenKind::Var => "`var`",
            TokenKind::If => "`if`",
            TokenKind::Else => "`else`",
            TokenKind::For => "`for`",
            TokenKind::In => "`in`",
            TokenKind::Continue => "`continue`",
            TokenKind::Break => "`break`",
            TokenKind::Return => "`return`",
            TokenKind::Match => "`match`",
            TokenKind::Test => "`test`",
            TokenKind::Mock => "`mock`",
            TokenKind::Requires => "`requires`",
            TokenKind::True => "`true`",
            TokenKind::False => "`false`",
            TokenKind::SelfKw => "`self`",
            TokenKind::Mut => "`mut`",
            TokenKind::Const => "`const`",
            TokenKind::Ident(_) => "identifier",
            TokenKind::IntLit(_) => "integer literal",
            TokenKind::FloatLit(_) => "float literal",
            TokenKind::DecimalLit(_) => "decimal literal",
            TokenKind::StringLit(_) => "string literal",
            TokenKind::InterpStart => "interpolated string",
            TokenKind::StringSegment(_) => "string segment",
            TokenKind::ExprStart => "`${`",
            TokenKind::ExprEnd => "`}`",
            TokenKind::InterpEnd => "end of interpolated string",
            TokenKind::LParen => "`(`",
            TokenKind::RParen => "`)`",
            TokenKind::LBrace => "`{`",
            TokenKind::RBrace => "`}`",
            TokenKind::LBracket => "`[`",
            TokenKind::RBracket => "`]`",
            TokenKind::Comma => "`,`",
            TokenKind::Colon => "`:`",
            TokenKind::ColonColon => "`::`",
            TokenKind::Semi => "`;`",
            TokenKind::Dot => "`.`",
            TokenKind::DotDot => "`..`",
            TokenKind::DotDotDot => "`...`",
            TokenKind::Question => "`?`",
            TokenKind::QuestionDot => "`?.`",
            TokenKind::QuestionQuestion => "`??`",
            TokenKind::Arrow => "`->`",
            TokenKind::FatArrow => "`=>`",
            TokenKind::Eq => "`=`",
            TokenKind::EqEq => "`==`",
            TokenKind::Bang => "`!`",
            TokenKind::BangEq => "`!=`",
            TokenKind::Lt => "`<`",
            TokenKind::LtEq => "`<=`",
            TokenKind::LtSlash => "`</`",
            TokenKind::Gt => "`>`",
            TokenKind::GtEq => "`>=`",
            TokenKind::SlashGt => "`/>`",
            TokenKind::Plus => "`+`",
            TokenKind::PlusEq => "`+=`",
            TokenKind::Minus => "`-`",
            TokenKind::MinusEq => "`-=`",
            TokenKind::Star => "`*`",
            TokenKind::StarEq => "`*=`",
            TokenKind::Slash => "`/`",
            TokenKind::SlashEq => "`/=`",
            TokenKind::Percent => "`%`",
            TokenKind::AmpAmp => "`&&`",
            TokenKind::Amp => "`&`",
            TokenKind::AmpEq => "`&=`",
            TokenKind::PipePipe => "`||`",
            TokenKind::Pipe => "`|`",
            TokenKind::PipeEq => "`|=`",
            TokenKind::Caret => "`^`",
            TokenKind::CaretEq => "`^=`",
            TokenKind::Eof => "end of file",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
    pub had_newline: bool,
}

pub fn tokenize(file_id: u32, src: &str) -> (Vec<Token>, Vec<Diagnostic>) {
    let mut lexer = Lexer {
        file_id,
        src,
        bytes: src.as_bytes(),
        pos: 0,
        base_offset: 0,
        saw_newline: false,
        tokens: Vec::new(),
        diagnostics: Vec::new(),
    };
    lexer.lex_normal(None);
    let eof_pos = src.len() as u32;
    lexer.tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span::new(file_id, eof_pos, eof_pos),
        had_newline: lexer.saw_newline,
    });
    (lexer.tokens, lexer.diagnostics)
}

struct Lexer<'a> {
    file_id: u32,
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    base_offset: u32,
    saw_newline: bool,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Lexer<'a> {
    fn span(&self, start: usize, end: usize) -> Span {
        Span::new(
            self.file_id,
            self.base_offset + start as u32,
            self.base_offset + end as u32,
        )
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    /// Lexes normal code tokens. When `stop_on_closing_brace` is `Some(depth)`,
    /// returns once the matching `}` for an `${...}` interpolation is reached
    /// (consuming that `}`).
    fn lex_normal(&mut self, mut brace_depth: Option<usize>) {
        while self.pos < self.bytes.len() {
            self.skip_whitespace_and_comments();
            let Some(b) = self.peek() else { break };
            let start = self.pos;

            match b {
                b'{' => {
                    self.pos += 1;
                    if let Some(d) = brace_depth.as_mut() {
                        *d += 1;
                    }
                    self.push(TokenKind::LBrace, start, self.pos);
                }
                b'}' => {
                    self.pos += 1;
                    if let Some(d) = brace_depth.as_mut() {
                        if *d == 0 {
                            return;
                        }
                        *d -= 1;
                    }
                    self.push(TokenKind::RBrace, start, self.pos);
                }
                b'(' => {
                    self.pos += 1;
                    self.push(TokenKind::LParen, start, self.pos);
                }
                b')' => {
                    self.pos += 1;
                    self.push(TokenKind::RParen, start, self.pos);
                }
                b'[' => {
                    self.pos += 1;
                    self.push(TokenKind::LBracket, start, self.pos);
                }
                b']' => {
                    self.pos += 1;
                    self.push(TokenKind::RBracket, start, self.pos);
                }
                b',' => {
                    self.pos += 1;
                    self.push(TokenKind::Comma, start, self.pos);
                }
                b';' => {
                    self.pos += 1;
                    self.push(TokenKind::Semi, start, self.pos);
                }
                b':' => {
                    if self.peek_at(1) == Some(b':') {
                        self.pos += 2;
                        self.push(TokenKind::ColonColon, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Colon, start, self.pos);
                    }
                }
                b'.' => {
                    if self.peek_at(1) == Some(b'.') && self.peek_at(2) == Some(b'.') {
                        self.pos += 3;
                        self.push(TokenKind::DotDotDot, start, self.pos);
                    } else if self.peek_at(1) == Some(b'.') {
                        self.pos += 2;
                        self.push(TokenKind::DotDot, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Dot, start, self.pos);
                    }
                }
                b'?' => {
                    if self.peek_at(1) == Some(b'.') {
                        self.pos += 2;
                        self.push(TokenKind::QuestionDot, start, self.pos);
                    } else if self.peek_at(1) == Some(b'?') {
                        self.pos += 2;
                        self.push(TokenKind::QuestionQuestion, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Question, start, self.pos);
                    }
                }
                b'=' => {
                    if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::EqEq, start, self.pos);
                    } else if self.peek_at(1) == Some(b'>') {
                        self.pos += 2;
                        self.push(TokenKind::FatArrow, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Eq, start, self.pos);
                    }
                }
                b'!' => {
                    if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::BangEq, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Bang, start, self.pos);
                    }
                }
                b'<' => {
                    if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::LtEq, start, self.pos);
                    } else if self.peek_at(1) == Some(b'/') {
                        self.pos += 2;
                        self.push(TokenKind::LtSlash, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Lt, start, self.pos);
                    }
                }
                b'>' => {
                    if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::GtEq, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Gt, start, self.pos);
                    }
                }
                b'+' => {
                    if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::PlusEq, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Plus, start, self.pos);
                    }
                }
                b'-' => {
                    if self.peek_at(1) == Some(b'>') {
                        self.pos += 2;
                        self.push(TokenKind::Arrow, start, self.pos);
                    } else if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::MinusEq, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Minus, start, self.pos);
                    }
                }
                b'*' => {
                    if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::StarEq, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Star, start, self.pos);
                    }
                }
                b'/' => {
                    if self.peek_at(1) == Some(b'>') {
                        self.pos += 2;
                        self.push(TokenKind::SlashGt, start, self.pos);
                    } else if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::SlashEq, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Slash, start, self.pos);
                    }
                }
                b'%' => {
                    self.pos += 1;
                    self.push(TokenKind::Percent, start, self.pos);
                }
                b'&' if self.peek_at(1) == Some(b'&') => {
                    self.pos += 2;
                    self.push(TokenKind::AmpAmp, start, self.pos);
                }
                b'&' if self.peek_at(1) == Some(b'=') => {
                    self.pos += 2;
                    self.push(TokenKind::AmpEq, start, self.pos);
                }
                b'&' => {
                    self.pos += 1;
                    self.push(TokenKind::Amp, start, self.pos);
                }
                b'^' => {
                    if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::CaretEq, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Caret, start, self.pos);
                    }
                }
                b'|' => {
                    if self.peek_at(1) == Some(b'|') {
                        self.pos += 2;
                        self.push(TokenKind::PipePipe, start, self.pos);
                    } else if self.peek_at(1) == Some(b'=') {
                        self.pos += 2;
                        self.push(TokenKind::PipeEq, start, self.pos);
                    } else {
                        self.pos += 1;
                        self.push(TokenKind::Pipe, start, self.pos);
                    }
                }
                b'$' if self.peek_at(1) == Some(b'{') => {
                    self.pos += 2;
                    self.push(TokenKind::ExprStart, start, self.pos);
                    self.lex_normal(Some(0));
                    self.push(TokenKind::ExprEnd, self.pos.saturating_sub(1), self.pos);
                }
                b'"' => {
                    if self.peek_at(1) == Some(b'"') && self.peek_at(2) == Some(b'"') {
                        self.lex_triple_string();
                    } else {
                        self.lex_double_string();
                    }
                }
                b'0'..=b'9' => self.lex_number(),
                b if is_ident_start(b) => self.lex_ident_or_keyword(),
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap_or('\0');
                    let len = ch.len_utf8().max(1);
                    self.pos += len;
                    let mut diag = Diagnostic::error(
                        "lexer",
                        format!("unexpected character `{ch}`"),
                        self.span(start, self.pos),
                    );
                    if ch == '\'' {
                        diag = diag
                            .with_help("RustScript uses double quotes `\"...\"` for all strings");
                    }
                    self.diagnostics.push(diag);
                }
            }
        }
    }

    fn push(&mut self, kind: TokenKind, start: usize, end: usize) {
        let span = self.span(start, end);
        let had_newline = self.saw_newline;
        self.saw_newline = false;
        self.tokens.push(Token {
            kind,
            span,
            had_newline,
        });
    }

    fn skip_whitespace_and_comments(&mut self) {
        loop {
            while let Some(b) = self.peek() {
                if b.is_ascii_whitespace() {
                    if b == b'\n' {
                        self.saw_newline = true;
                    }
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if self.peek() == Some(b'/') && self.peek_at(1) == Some(b'/') {
                self.pos += 2;
                while let Some(b) = self.peek() {
                    self.pos += 1;
                    if b == b'\n' {
                        self.saw_newline = true;
                        break;
                    }
                }
                continue;
            }
            if self.peek() == Some(b'/') && self.peek_at(1) == Some(b'*') {
                let comment_start = self.pos;
                self.pos += 2;
                let mut depth = 1usize;
                while self.pos < self.bytes.len() && depth > 0 {
                    if self.peek() == Some(b'/') && self.peek_at(1) == Some(b'*') {
                        depth += 1;
                        self.pos += 2;
                    } else if self.peek() == Some(b'*') && self.peek_at(1) == Some(b'/') {
                        depth -= 1;
                        self.pos += 2;
                    } else {
                        if self.peek() == Some(b'\n') {
                            self.saw_newline = true;
                        }
                        self.pos += 1;
                    }
                }
                if depth > 0 {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "lexer",
                            "unterminated block comment",
                            self.span(comment_start, self.pos),
                        )
                        .with_help("add closing `*/` to terminate the block comment"),
                    );
                }
                continue;
            }
            break;
        }
    }

    fn lex_ident_or_keyword(&mut self) {
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if is_ident_continue(b) {
                self.pos += 1;
            } else {
                break;
            }
        }
        let word = &self.src[start..self.pos];
        let kind = KEYWORDS
            .iter()
            .find(|(keyword, _)| *keyword == word)
            .map_or_else(
                || TokenKind::Ident(word.to_string()),
                |(_, kind)| kind.clone(),
            );
        self.push(kind, start, self.pos);
    }

    fn lex_number(&mut self) {
        let start = self.pos;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }

        let mut is_float = false;
        if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|n| n.is_ascii_digit()) {
            is_float = true;
            self.pos += 1;
            while let Some(b) = self.peek() {
                if b.is_ascii_digit() || b == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        if matches!(self.peek(), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(self.peek_at(1), Some(b'+' | b'-')));
            if self.peek_at(1 + sign).is_some_and(|b| b.is_ascii_digit()) {
                let digits_from = self.pos + 1 + sign;
                self.pos = digits_from;
                while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                    self.pos += 1;
                }
                let written = &self.src[start..self.pos];
                self.diagnostics.push(
                    Diagnostic::error(
                        "lexer",
                        format!("a number is not written with an exponent: `{written}`"),
                        self.span(start, self.pos),
                    )
                    .with_help(match written_out(written) {
                        Some(number) => format!("write the number out: `{number}`"),
                        None => "write the number out in full: a `Float` has no exponent form"
                            .to_string(),
                    }),
                );
                self.push(TokenKind::FloatLit(0.0), start, self.pos);
                return;
            }
        }

        let is_decimal =
            self.peek() == Some(b'd') && !self.peek_at(1).is_some_and(is_ident_continue);
        self.report_other_spelling_of_number(start, is_float, is_decimal);

        // Check `d` suffix for exact Decimal literals (`19.99d`, `0d`)
        if is_decimal {
            let num_raw: String = self.src[start..self.pos]
                .chars()
                .filter(|&c| c != '_')
                .collect();
            self.pos += 1;
            if let Some(diagnostic) = decimal_literal_error(&num_raw, self.span(start, self.pos)) {
                self.diagnostics.push(diagnostic);
                self.push(TokenKind::DecimalLit("0".to_string()), start, self.pos);
                return;
            }
            self.push(TokenKind::DecimalLit(num_raw), start, self.pos);
            return;
        }

        let cleaned: String = self.src[start..self.pos]
            .chars()
            .filter(|&c| c != '_')
            .collect();

        if is_float {
            match cleaned.parse::<f64>() {
                Ok(v) => self.push(TokenKind::FloatLit(v), start, self.pos),
                Err(_) => self.diagnostics.push(Diagnostic::error(
                    "lexer",
                    format!("invalid float literal `{}`", &self.src[start..self.pos]),
                    self.span(start, self.pos),
                )),
            }
        } else {
            match cleaned.parse::<i64>() {
                Ok(v) => self.push(TokenKind::IntLit(v), start, self.pos),
                Err(_) => self.diagnostics.push(
                    Diagnostic::error(
                        "lexer",
                        format!(
                            "integer literal `{}` overflows 64-bit `Int`",
                            &self.src[start..self.pos]
                        ),
                        self.span(start, self.pos),
                    )
                    .with_help("use a `Decimal` literal (`...d`) for larger exact numbers"),
                ),
            }
        }
    }

    /// A number has one spelling: no `_` between digits, no zeros in front,
    /// and for a `Float` no zero at the end of the fraction (`1.5`, not
    /// `1.50`). A `Decimal` keeps the digits of its fraction, they are part of
    /// its value. The token is still produced, so the line is parsed.
    fn report_other_spelling_of_number(&mut self, start: usize, is_float: bool, is_decimal: bool) {
        let written = &self.src[start..self.pos];
        let suffix = if is_decimal { "d" } else { "" };
        let end = self.pos + suffix.len();
        let plain: String = written.chars().filter(|&c| c != '_').collect();
        let (whole, fraction) = match plain.split_once('.') {
            Some((whole, fraction)) => (whole, Some(fraction)),
            None => (plain.as_str(), None),
        };
        let whole_without_zeros = match whole.trim_start_matches('0') {
            "" => "0",
            rest => rest,
        };
        let fraction_without_zeros = fraction.map(|fraction| {
            if is_float && !is_decimal {
                match fraction.trim_end_matches('0') {
                    "" => "0",
                    rest => rest,
                }
            } else {
                fraction
            }
        });
        let one_way = match fraction_without_zeros {
            Some(fraction) => format!("{whole_without_zeros}.{fraction}{suffix}"),
            None => format!("{whole_without_zeros}{suffix}"),
        };

        let message = if written.contains('_') {
            format!("`{written}{suffix}` is written without `_`")
        } else if whole != whole_without_zeros {
            format!("`{written}{suffix}` is written without zeros in front")
        } else if fraction != fraction_without_zeros {
            format!("`{written}{suffix}` is written without the zero at the end")
        } else {
            return;
        };
        self.diagnostics.push(
            Diagnostic::error("spelling", message, self.span(start, end))
                .with_help(format!("write `{one_way}`")),
        );
    }

    fn lex_double_string(&mut self) {
        let str_start = self.pos;
        self.pos += 1; // consume opening `"`
        let mut buf = String::new();
        let mut is_interpolated = false;

        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    if is_interpolated {
                        if !buf.is_empty() {
                            self.push(TokenKind::StringSegment(buf), str_start, self.pos);
                        }
                        self.push(TokenKind::InterpEnd, self.pos - 1, self.pos);
                    } else {
                        self.push(TokenKind::StringLit(buf), str_start, self.pos);
                    }
                    return;
                }
                b'$' if self.peek_at(1) == Some(b'{') => {
                    if !is_interpolated {
                        is_interpolated = true;
                        self.push(TokenKind::InterpStart, str_start, str_start + 1);
                    }
                    if !buf.is_empty() {
                        let seg = std::mem::take(&mut buf);
                        self.push(TokenKind::StringSegment(seg), str_start, self.pos);
                    }
                    let expr_open = self.pos;
                    self.pos += 2; // consume `${`
                    self.push(TokenKind::ExprStart, expr_open, self.pos);
                    self.lex_normal(Some(0));
                    self.push(TokenKind::ExprEnd, self.pos.saturating_sub(1), self.pos);
                }
                b'\\' => {
                    self.pos += 1;
                    if let Some(esc) = self.peek() {
                        self.pos += 1;
                        match esc {
                            b'n' => buf.push('\n'),
                            b'r' => buf.push('\r'),
                            b't' => buf.push('\t'),
                            b'"' => buf.push('"'),
                            b'\\' => buf.push('\\'),
                            b'u' => {
                                let escape_start = self.pos - 2;
                                if let Some(ch) = self.lex_unicode_escape(escape_start) {
                                    buf.push(ch);
                                }
                            }
                            b'$' => {
                                if self.peek() != Some(b'{') {
                                    self.diagnostics.push(
                                        Diagnostic::error(
                                            "spelling",
                                            "`\\$` is written `$`",
                                            self.span(self.pos - 2, self.pos),
                                        )
                                        .with_help(
                                            "remove the `\\`: a `$` needs it only before `{`, as in `\\${name}`",
                                        ),
                                    );
                                }
                                buf.push('$');
                            }
                            _ => {
                                self.diagnostics.push(
                                    Diagnostic::error(
                                        "lexer",
                                        format!("unknown escape sequence `\\{}`", esc as char),
                                        self.span(self.pos - 2, self.pos),
                                    )
                                    .with_help(
                                        "valid escapes are `\\n`, `\\r`, `\\t`, `\\\"`, `\\\\`, `\\u{e9}` and `\\${` for a literal `${`",
                                    ),
                                );
                            }
                        }
                    }
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap();
                    self.pos += ch.len_utf8();
                    buf.push(ch);
                }
            }
        }

        self.diagnostics.push(
            Diagnostic::error(
                "lexer",
                "unterminated string literal",
                self.span(str_start, self.pos),
            )
            .with_help("add a closing `\"`"),
        );
    }

    /// The rest of `\u{...}`, after the `u`: 1 to 6 hex digits of a Unicode
    /// scalar value between braces. One error for a form that is not that.
    fn lex_unicode_escape(&mut self, escape_start: usize) -> Option<char> {
        let digits_start = self.pos;
        if self.peek() != Some(b'{') {
            self.diagnostics.push(
                Diagnostic::error(
                    "lexer",
                    "`\\u` is written with its digits between braces",
                    self.span(escape_start, self.pos),
                )
                .with_help("write `\\u{e9}`: 1 to 6 hex digits of a Unicode scalar value"),
            );
            return None;
        }
        self.pos += 1;
        let hex_start = self.pos;
        while self
            .peek()
            .is_some_and(|b| b != b'}' && b != b'"' && b != b'\n')
        {
            self.pos += 1;
        }
        let hex = self.src[hex_start..self.pos].to_string();
        let closed = self.peek() == Some(b'}');
        if closed {
            self.pos += 1;
        }
        let value = (closed && (1..=6).contains(&hex.len()))
            .then(|| u32::from_str_radix(&hex, 16).ok())
            .flatten()
            .and_then(char::from_u32);
        if value.is_none() {
            let written = &self.src[escape_start..self.pos.max(digits_start)];
            self.diagnostics.push(
                Diagnostic::error(
                    "lexer",
                    format!("`{written}` is not a Unicode character"),
                    self.span(escape_start, self.pos),
                )
                .with_help(format!(
                    "write 1 to 6 hex digits of a Unicode scalar value, as in `\\u{{e9}}`; `D800` to `DFFF` and values above `10FFFF` are not characters{}",
                    if closed { "" } else { " (and close the braces with `}`)" }
                )),
            );
        }
        value
    }

    fn lex_triple_string(&mut self) {
        let str_start = self.pos;
        self.pos += 3; // consume opening `"""`
        let body_start = self.pos;

        // Scan forward to matching closing `"""`, respecting escapes and `${ ... }`
        let mut interp_depth = 0usize;
        let mut body_end = None;
        while self.pos < self.bytes.len() {
            if interp_depth == 0
                && self.peek() == Some(b'"')
                && self.peek_at(1) == Some(b'"')
                && self.peek_at(2) == Some(b'"')
            {
                body_end = Some(self.pos);
                self.pos += 3;
                break;
            }
            match self.bytes[self.pos] {
                b'\\' => self.pos = (self.pos + 2).min(self.bytes.len()),
                b'$' if self.peek_at(1) == Some(b'{') => {
                    interp_depth += 1;
                    self.pos += 2;
                }
                b'{' if interp_depth > 0 => {
                    interp_depth += 1;
                    self.pos += 1;
                }
                b'}' if interp_depth > 0 => {
                    interp_depth -= 1;
                    self.pos += 1;
                }
                _ => self.pos += 1,
            }
        }

        let Some(end_idx) = body_end else {
            self.diagnostics.push(
                Diagnostic::error(
                    "lexer",
                    "unterminated multiline `\"\"\"` string literal",
                    self.span(str_start, self.pos),
                )
                .with_help("add closing `\"\"\"` on its own indented line"),
            );
            return;
        };

        let raw = &self.src[body_start..end_idx];
        let dedented = dedent_triple_quoted(raw);

        // If no unescaped `${`, emit a single StringLit; otherwise re-lex as an interpolated string!
        if !contains_unescaped_interp(&dedented) {
            if has_needless_dollar_escape(&dedented) {
                self.diagnostics.push(
                    Diagnostic::error(
                        "spelling",
                        "`\\$` is written `$`",
                        self.span(str_start, self.pos),
                    )
                    .with_help(
                        "remove the `\\`: a `$` needs it only before `{`, as in `\\${name}`",
                    ),
                );
            }
            self.push(
                TokenKind::StringLit(unescape_multiline(&dedented)),
                str_start,
                self.pos,
            );
        } else {
            let wrapped = format!("\"{}\"", dedented.replace('"', "\\\""));
            let mut sub = Lexer {
                file_id: self.file_id,
                src: &wrapped,
                bytes: wrapped.as_bytes(),
                pos: 0,
                base_offset: self.base_offset + str_start as u32,
                saw_newline: self.saw_newline,
                tokens: Vec::new(),
                diagnostics: Vec::new(),
            };
            self.saw_newline = false;
            sub.lex_double_string();
            let full_span = self.span(str_start, self.pos);
            for mut tok in sub.tokens {
                tok.span = full_span;
                self.tokens.push(tok);
            }
            self.diagnostics.extend(sub.diagnostics);
        }
    }
}

fn dedent_triple_quoted(raw: &str) -> String {
    let stripped = raw
        .strip_prefix("\r\n")
        .or_else(|| raw.strip_prefix('\n'))
        .unwrap_or(raw);

    let lines: Vec<&str> = stripped.split('\n').collect();
    if lines.is_empty() {
        return String::new();
    }

    // Swift-style: if the final line before `"""` is whitespace-only, its length defines the base indent
    // and that trailing newline before `"""` is stripped.
    let (content_lines, closing_indent) =
        if lines.len() >= 2 && lines.last().is_some_and(|l| l.trim().is_empty()) {
            let indent = lines.last().unwrap().len();
            (&lines[..lines.len() - 1], Some(indent))
        } else {
            (&lines[..], None)
        };

    let min_indent = closing_indent.unwrap_or_else(|| {
        content_lines
            .iter()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.bytes().take_while(|b| *b == b' ' || *b == b'\t').count())
            .min()
            .unwrap_or(0)
    });

    content_lines
        .iter()
        .map(|line| {
            let line = line.strip_suffix('\r').unwrap_or(line);
            let removable = line
                .bytes()
                .take(min_indent)
                .take_while(|b| *b == b' ' || *b == b'\t')
                .count();
            &line[removable..]
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn contains_unescaped_interp(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            i += 2;
            continue;
        }
        if bytes[i] == b'$' && bytes.get(i + 1) == Some(&b'{') {
            return true;
        }
        i += 1;
    }
    false
}

/// Whether a text has a `\\$` that is not followed by `{`.
fn has_needless_dollar_escape(s: &str) -> bool {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' {
            if bytes.get(i + 1) == Some(&b'$') && bytes.get(i + 2) != Some(&b'{') {
                return true;
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    false
}

fn unescape_multiline(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(next) = chars.next() {
                match next {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '$' => out.push('$'),
                    'u' => {
                        let rest = chars.as_str();
                        let escaped = rest
                            .strip_prefix('{')
                            .and_then(|inner| inner.split_once('}'))
                            .filter(|(hex, _)| (1..=6).contains(&hex.len()))
                            .and_then(|(hex, _)| u32::from_str_radix(hex, 16).ok())
                            .and_then(char::from_u32);
                        match escaped {
                            Some(ch) => {
                                out.push(ch);
                                let used = rest.find('}').map_or(0, |at| at + 1);
                                chars = rest[used..].chars();
                            }
                            None => out.push_str("\\u"),
                        }
                    }
                    other => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b >= 0x80
}

fn is_ident_continue(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b >= 0x80
}

/// `1.5e3` as the `Float` literal `1500.0`, when that is short enough to read.
fn written_out(with_exponent: &str) -> Option<String> {
    let value: f64 = with_exponent.replace('_', "").parse().ok()?;
    let mut text = format!("{value}");
    if !text.contains('.') {
        text.push_str(".0");
    }
    (value.is_finite() && text.len() <= 24).then_some(text)
}

/// A `Decimal` keeps its digits in a 128-bit integer and has at most 255
/// fractional digits; a literal beyond that cannot be stored.
fn decimal_literal_error(literal: &str, span: Span) -> Option<Diagnostic> {
    const MAX_FRACTION_DIGITS: usize = 255;
    let (whole, fraction) = literal.split_once('.').unwrap_or((literal, ""));
    let fits = |fraction: &str| format!("{whole}{fraction}").parse::<i128>().is_ok();
    if fraction.len() <= MAX_FRACTION_DIGITS && fits(fraction) {
        return None;
    }
    let mut kept = &fraction[..fraction.len().min(MAX_FRACTION_DIGITS)];
    while !kept.is_empty() && !fits(kept) {
        kept = &kept[..kept.len() - 1];
    }
    let limit = "a `Decimal` has at most 39 digits and 255 fractional digits";
    let help = if fits(kept) {
        let nearest = if kept.is_empty() {
            whole.to_string()
        } else {
            format!("{whole}.{kept}")
        };
        format!("{limit}; the nearest literal that fits is `{nearest}d`")
    } else {
        format!("{limit}; this whole part is too large")
    };
    Some(
        Diagnostic::error(
            "lexer",
            format!("decimal literal `{literal}d` does not fit in a `Decimal`"),
            span,
        )
        .with_help(help),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexes_decimals_ints_and_floats() {
        let (tokens, diags) = tokenize(0, "42 1000 2.5 19.99d 0d");
        assert!(diags.is_empty(), "{diags:?}");
        let kinds: Vec<_> = tokens.into_iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::IntLit(42),
                TokenKind::IntLit(1000),
                TokenKind::FloatLit(2.5),
                TokenKind::DecimalLit("19.99".into()),
                TokenKind::DecimalLit("0".into()),
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn lexes_string_interpolation_and_json_braces() {
        let (tokens, diags) = tokenize(0, r#""{ \"ok\": true } ${user.name} (${years}y)""#);
        assert!(diags.is_empty(), "{diags:?}");
        let kinds: Vec<_> = tokens.into_iter().map(|t| t.kind).collect();
        assert_eq!(
            kinds,
            vec![
                TokenKind::InterpStart,
                TokenKind::StringSegment("{ \"ok\": true } ".into()),
                TokenKind::ExprStart,
                TokenKind::Ident("user".into()),
                TokenKind::Dot,
                TokenKind::Ident("name".into()),
                TokenKind::ExprEnd,
                TokenKind::StringSegment(" (".into()),
                TokenKind::ExprStart,
                TokenKind::Ident("years".into()),
                TokenKind::ExprEnd,
                TokenKind::StringSegment("y)".into()),
                TokenKind::InterpEnd,
                TokenKind::Eof,
            ]
        );
    }

    #[test]
    fn dedents_multiline_sql_strings() {
        let src = "let q = \"\"\"\n    SELECT id, code\n    FROM degree\n    WHERE years >= 3\n    \"\"\"";
        let (tokens, diags) = tokenize(0, src);
        assert!(diags.is_empty(), "{diags:?}");
        assert_eq!(
            tokens[3].kind,
            TokenKind::StringLit("SELECT id, code\nFROM degree\nWHERE years >= 3".into())
        );
    }

    #[test]
    fn lexes_optional_spread_and_html_tokens() {
        let (tokens, diags) = tokenize(0, "a?.b ?? c ...d <div class=\"x\" /> </div>");
        assert!(diags.is_empty(), "{diags:?}");
        let kinds: Vec<_> = tokens.into_iter().map(|t| t.kind).collect();
        assert!(kinds.contains(&TokenKind::QuestionDot));
        assert!(kinds.contains(&TokenKind::QuestionQuestion));
        assert!(kinds.contains(&TokenKind::DotDotDot));
        assert!(kinds.contains(&TokenKind::SlashGt));
        assert!(kinds.contains(&TokenKind::LtSlash));
    }
}

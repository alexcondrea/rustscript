//! Canonical zero-config formatter for RustScript (`.rsx`).

use rsc_diagnostics::{Diagnostic, Span};
use rsc_parser::ast::*;

const MAX_LINE_WIDTH: usize = 100;
const INDENT_SPACES: usize = 4;

/// Formats RustScript source code into canonical style.
///
/// Returns `Err(diags)` immediately if `src` fails to lex or parse so invalid
/// files are never clobbered.
pub fn format_source(src: &str) -> Result<String, Vec<Diagnostic>> {
    let (module, mut diags) = rsc_parser::parse_source(0, src);
    // A spelling the compiler rejects is still read here: writing the one
    // spelling in its place is what formatting is for.
    diags.retain(|diagnostic| diagnostic.phase != rsc_diagnostics::SPELLING);
    if !diags.is_empty() {
        return Err(diags);
    }

    let line_starts = compute_line_starts(src);
    let comments = extract_comments(src);

    let mut fmt = Formatter {
        src,
        line_starts,
        comments,
        cursor: 0,
        out: String::with_capacity(src.len()),
        indent: 0,
    };

    fmt.format_module(&module);
    Ok(fmt.out)
}

#[derive(Debug, Clone)]
struct Comment {
    start: u32,
    end: u32,
    line: usize,
    text: String,
    is_standalone: bool,
}

fn compute_line_starts(src: &str) -> Vec<u32> {
    let mut line_starts = vec![0];
    for (idx, b) in src.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push((idx + 1) as u32);
        }
    }
    line_starts
}

/// Extracts all `// ...` line comments outside string literals, `"""` multiline
/// strings, and `/* ... */` block comments, preserving interpolation `${...}` nesting.
fn extract_comments(src: &str) -> Vec<Comment> {
    struct Scanner<'a> {
        src: &'a str,
        bytes: &'a [u8],
        pos: usize,
        line: usize,
        line_start: usize,
        comments: Vec<Comment>,
    }

    impl<'a> Scanner<'a> {
        fn peek(&self) -> Option<u8> {
            self.bytes.get(self.pos).copied()
        }

        fn peek_at(&self, offset: usize) -> Option<u8> {
            self.bytes.get(self.pos + offset).copied()
        }

        fn scan_normal(&mut self, mut brace_depth: Option<usize>) {
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                match b {
                    b'\n' => {
                        self.pos += 1;
                        self.line += 1;
                        self.line_start = self.pos;
                    }
                    b'/' if self.peek_at(1) == Some(b'/') => {
                        let start = self.pos;
                        let is_standalone = self.src[self.line_start..start]
                            .bytes()
                            .all(|c| c == b' ' || c == b'\t' || c == b'\r');
                        let comment_line = self.line;
                        self.pos += 2;
                        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'\n' {
                            self.pos += 1;
                        }
                        let raw_end = self.pos;
                        let text = self.src[start..raw_end]
                            .trim_end_matches(&['\r', ' ', '\t'][..])
                            .to_string();
                        self.comments.push(Comment {
                            start: start as u32,
                            end: raw_end as u32,
                            line: comment_line,
                            text,
                            is_standalone,
                        });
                    }
                    b'/' if self.peek_at(1) == Some(b'*') => {
                        let start = self.pos;
                        let is_standalone = self.src[self.line_start..start]
                            .bytes()
                            .all(|c| c == b' ' || c == b'\t' || c == b'\r');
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
                                if self.bytes[self.pos] == b'\n' {
                                    self.line += 1;
                                    self.line_start = self.pos + 1;
                                }
                                self.pos += 1;
                            }
                        }
                        self.comments.push(Comment {
                            start: start as u32,
                            end: self.pos as u32,
                            line: self.line,
                            text: self.src[start..self.pos].to_string(),
                            is_standalone,
                        });
                    }
                    b'"' => {
                        if self.peek_at(1) == Some(b'"') && self.peek_at(2) == Some(b'"') {
                            self.scan_triple_string();
                        } else {
                            self.scan_double_string();
                        }
                    }
                    b'$' if self.peek_at(1) == Some(b'{') => {
                        self.pos += 2;
                        self.scan_normal(Some(0));
                    }
                    b'{' => {
                        self.pos += 1;
                        if let Some(d) = brace_depth.as_mut() {
                            *d += 1;
                        }
                    }
                    b'}' => {
                        self.pos += 1;
                        if let Some(d) = brace_depth.as_mut() {
                            if *d == 0 {
                                return;
                            }
                            *d -= 1;
                        }
                    }
                    _ => {
                        self.pos += 1;
                    }
                }
            }
        }

        fn scan_double_string(&mut self) {
            self.pos += 1; // opening `"`
            while self.pos < self.bytes.len() {
                match self.bytes[self.pos] {
                    b'"' => {
                        self.pos += 1;
                        return;
                    }
                    b'\\' => {
                        self.pos += 1;
                        if let Some(next) = self.peek() {
                            if next == b'\n' {
                                self.line += 1;
                                self.line_start = self.pos + 1;
                            }
                            self.pos += 1;
                        }
                    }
                    b'$' if self.peek_at(1) == Some(b'{') => {
                        self.pos += 2;
                        self.scan_normal(Some(0));
                    }
                    b'\n' => {
                        self.pos += 1;
                        self.line += 1;
                        self.line_start = self.pos;
                    }
                    _ => {
                        self.pos += 1;
                    }
                }
            }
        }

        fn scan_triple_string(&mut self) {
            self.pos += 3; // opening `"""`
            while self.pos < self.bytes.len() {
                if self.peek() == Some(b'"')
                    && self.peek_at(1) == Some(b'"')
                    && self.peek_at(2) == Some(b'"')
                {
                    self.pos += 3;
                    return;
                }
                match self.bytes[self.pos] {
                    b'\\' => {
                        self.pos += 1;
                        if let Some(next) = self.peek() {
                            if next == b'\n' {
                                self.line += 1;
                                self.line_start = self.pos + 1;
                            }
                            self.pos += 1;
                        }
                    }
                    b'$' if self.peek_at(1) == Some(b'{') => {
                        self.pos += 2;
                        self.scan_normal(Some(0));
                    }
                    b'\n' => {
                        self.pos += 1;
                        self.line += 1;
                        self.line_start = self.pos;
                    }
                    _ => {
                        self.pos += 1;
                    }
                }
            }
        }
    }

    let mut scanner = Scanner {
        src,
        bytes: src.as_bytes(),
        pos: 0,
        line: 1,
        line_start: 0,
        comments: Vec::new(),
    };
    scanner.scan_normal(None);
    scanner.comments
}

struct Formatter<'a> {
    src: &'a str,
    line_starts: Vec<u32>,
    comments: Vec<Comment>,
    cursor: usize,
    out: String,
    indent: usize,
}

impl<'a> Formatter<'a> {
    fn line_of(&self, byte_offset: u32) -> usize {
        let clamped = (byte_offset as usize).min(self.src.len()) as u32;
        let idx = match self.line_starts.binary_search(&clamped) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        idx + 1
    }

    fn current_col(&self) -> usize {
        match self.out.rfind('\n') {
            Some(pos) => self.out[pos + 1..].chars().count(),
            None => self.out.chars().count(),
        }
    }

    fn push_indent(&mut self) {
        for _ in 0..self.indent {
            self.out.push(' ');
        }
    }

    fn push_str(&mut self, s: &str) {
        self.out.push_str(s);
    }

    fn push_char(&mut self, c: char) {
        self.out.push(c);
    }

    fn has_comments_inside(&self, span: Span) -> bool {
        self.comments[self.cursor..]
            .iter()
            .take_while(|c| c.start < span.end)
            .any(|c| c.start >= span.start && c.end <= span.end)
    }

    fn emit_trailing_comment_on_line(&mut self, line: usize) {
        if let Some(c) = self.comments.get(self.cursor)
            && !c.is_standalone
            && c.line == line
        {
            let text = c.text.clone();
            self.cursor += 1;
            self.out.push(' ');
            self.out.push_str(&text);
        }
    }

    fn emit_comments_before(&mut self, limit: u32, prev_end_line: &mut Option<usize>) {
        while self.cursor < self.comments.len() && self.comments[self.cursor].start < limit {
            let c = self.comments[self.cursor].clone();
            self.cursor += 1;
            if let Some(prev) = *prev_end_line
                && prev + 1 < c.line
            {
                self.out.push('\n');
            }
            self.push_indent();
            self.out.push_str(&c.text);
            self.out.push('\n');
            *prev_end_line = Some(c.line);
        }
    }

    fn try_inline(&mut self, span: Span, f: impl FnOnce(&mut Self)) -> bool {
        if self.has_comments_inside(span) {
            return false;
        }
        let col_before = self.current_col();
        let saved_len = self.out.len();
        let saved_cursor = self.cursor;
        f(self);
        let written = &self.out[saved_len..];
        if !written.contains('\n') && col_before + written.chars().count() <= MAX_LINE_WIDTH {
            true
        } else {
            self.out.truncate(saved_len);
            self.cursor = saved_cursor;
            false
        }
    }

    // --- Module & Items ---

    fn format_module(&mut self, module: &Module) {
        let uses_already_at_top = {
            let mut seen_non_use = false;
            let mut ok = true;
            for item in &module.items {
                match item {
                    Item::Use(_) if seen_non_use => {
                        ok = false;
                        break;
                    }
                    Item::Use(_) => {}
                    _ => seen_non_use = true,
                }
            }
            ok
        };

        if uses_already_at_top {
            self.format_module_items_in_order(&module.items);
        } else {
            self.format_module_reordering_uses(&module.items);
        }

        // Trailing file-end comments
        if self.cursor < self.comments.len() {
            if !self.out.is_empty() && !self.out.ends_with("\n\n") {
                self.out.push('\n');
            }
            let mut prev_line = None;
            self.emit_comments_before(u32::MAX, &mut prev_line);
        }

        while self.out.ends_with("\n\n") {
            self.out.pop();
        }
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
    }

    fn format_module_items_in_order(&mut self, items: &[Item]) {
        let mut prev_is_use = false;
        let mut prev_is_const = false;
        let mut prev_end_line: Option<usize> = None;

        for (idx, item) in items.iter().enumerate() {
            let span = item_span(item);
            let is_use = matches!(item, Item::Use(_));
            let is_const = matches!(item, Item::Const(_));
            let item_start_line = self.line_of(span.start);

            let has_leading_comments = self
                .comments
                .get(self.cursor)
                .is_some_and(|c| c.start < span.start);

            if idx > 0 {
                if (prev_is_use && is_use) || (prev_is_const && is_const) {
                    // Consecutive `use` items, and consecutive `const` items, stay together without blank lines unless separated by a blank-lined comment.
                } else {
                    self.out.push('\n');
                    // Reset prev_end_line so comments immediately after the separator blank line
                    // don't emit a second blank line.
                    prev_end_line = None;
                }
            }

            if has_leading_comments {
                let mut comment_prev =
                    if idx == 0 || (prev_is_use && is_use) || (prev_is_const && is_const) {
                        prev_end_line
                    } else {
                        None
                    };
                self.emit_comments_before(span.start, &mut comment_prev);
                if let Some(last_c_line) = comment_prev
                    && last_c_line + 1 < item_start_line
                {
                    self.out.push('\n');
                }
            }

            self.format_item(item);
            let end_line = self.line_of(span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.out.push('\n');

            prev_is_use = is_use;
            prev_is_const = is_const;
            prev_end_line = Some(end_line);
        }
    }

    fn format_module_reordering_uses(&mut self, items: &[Item]) {
        let mut use_items = Vec::new();
        let mut other_items = Vec::new();
        for item in items {
            if matches!(item, Item::Use(_)) {
                use_items.push(item);
            } else {
                other_items.push(item);
            }
        }

        // Emit file-level header comments before the first item if separated by a blank line.
        if let Some(first_item) = items.first() {
            let first_span = item_span(first_item);
            let first_line = self.line_of(first_span.start);
            let mut header_end = None;
            let mut scan = self.cursor;
            while scan < self.comments.len() && self.comments[scan].start < first_span.start {
                header_end = Some(self.comments[scan].line);
                scan += 1;
            }
            if let Some(h_end) = header_end
                && h_end + 1 < first_line
            {
                let mut prev = None;
                self.emit_comments_before(first_span.start, &mut prev);
                self.out.push('\n');
            }
        }

        for item in &use_items {
            self.format_item(item);
            let end_line = self.line_of(item_span(item).end);
            self.emit_trailing_comment_on_line(end_line);
            self.out.push('\n');
        }

        if !use_items.is_empty() && !other_items.is_empty() {
            self.out.push('\n');
        }

        let mut prev_end_line: Option<usize> = None;
        for (idx, item) in other_items.iter().enumerate() {
            let span = item_span(item);
            let item_start_line = self.line_of(span.start);
            let both_const = idx > 0
                && matches!(item, Item::Const(_))
                && matches!(other_items[idx - 1], Item::Const(_));
            if idx > 0 && !both_const {
                self.out.push('\n');
            }
            let mut comment_prev = None;
            if self
                .comments
                .get(self.cursor)
                .is_some_and(|c| c.start < span.start)
            {
                self.emit_comments_before(span.start, &mut comment_prev);
                if let Some(last_c_line) = comment_prev
                    && last_c_line + 1 < item_start_line
                {
                    self.out.push('\n');
                }
            }
            let _ = prev_end_line;
            self.format_item(item);
            let end_line = self.line_of(span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.out.push('\n');
            prev_end_line = Some(end_line);
        }
    }

    fn format_item(&mut self, item: &Item) {
        match item {
            Item::Use(u) => self.format_use(u),
            Item::Struct(s) => self.format_struct(s),
            Item::Enum(e) => self.format_enum(e),
            Item::Interface(i) => self.format_interface(i),
            Item::Impl(im) => self.format_impl(im),
            Item::Capability(c) => self.format_capability(c),
            Item::Const(c) => self.format_const(c),
            Item::Fn(f) => self.format_fn_decl(f),
            Item::FnSig(sig) => self.format_fn_sig(sig, true),
            Item::Test(t) => self.format_test(t),
        }
    }

    fn format_const(&mut self, c: &ConstDecl) {
        if c.is_pub {
            self.push_str("pub ");
        }
        self.push_str("const ");
        self.push_str(&c.name);
        self.push_str(": ");
        self.format_type(&c.ty);
        self.push_str(" = ");
        self.format_expr(&c.value, true);
    }

    fn format_use(&mut self, u: &UseDecl) {
        self.push_str("use ");
        self.push_str(&u.path.join("/"));
        match u.symbols.len() {
            0 => {}
            _ => {
                let mut syms = u.symbols.clone();
                syms.sort();
                self.push_str("::{");
                self.push_str(&syms.join(", "));
                self.push_char('}');
            }
        }
    }

    fn format_type_params(&mut self, params: &[String]) {
        self.format_bounded_type_params(params, &[]);
    }

    fn format_bounded_type_params(&mut self, params: &[String], bounds: &[TypeBound]) {
        if !params.is_empty() {
            self.push_char('<');
            for (index, param) in params.iter().enumerate() {
                if index > 0 {
                    self.push_str(", ");
                }
                self.push_str(param);
                if let Some(bound) = bounds.iter().find(|bound| &bound.param == param) {
                    self.push_str(": ");
                    self.push_str(bound.bound.name());
                }
            }
            self.push_char('>');
        }
    }

    fn format_struct(&mut self, s: &StructDecl) {
        if s.is_pub {
            self.push_str("pub ");
        }
        self.push_str("struct ");
        self.push_str(&s.name);
        self.format_type_params(&s.type_params);

        if s.fields.is_empty() && !self.has_comments_inside(s.span) {
            self.push_str(" {}");
            return;
        }

        self.push_str(" {");
        self.emit_open_brace_comment(s.span);
        self.push_char('\n');
        self.indent += INDENT_SPACES;

        let mut prev_end_line = None;
        for field in &s.fields {
            self.emit_comments_before(field.span.start, &mut prev_end_line);
            self.push_indent();
            self.format_field_decl(field);
            self.push_char(',');
            let end_line = self.line_of(field.span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }

        self.emit_comments_before(s.span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_char('}');
    }

    fn format_field_decl(&mut self, f: &FieldDecl) {
        if f.is_pub {
            self.push_str("pub ");
        }
        self.push_str(&f.name);
        self.push_str(": ");
        self.format_type(&f.ty);
        if let Some(def) = &f.default {
            self.push_str(" = ");
            self.format_expr(def, true);
        }
    }

    fn format_enum(&mut self, e: &EnumDecl) {
        if e.is_pub {
            self.push_str("pub ");
        }
        self.push_str("enum ");
        self.push_str(&e.name);
        self.format_type_params(&e.type_params);

        if e.variants.is_empty() && !self.has_comments_inside(e.span) {
            self.push_str(" {}");
            return;
        }

        self.push_str(" {");
        self.emit_open_brace_comment(e.span);
        self.push_char('\n');
        self.indent += INDENT_SPACES;

        let mut prev_end_line = None;
        for var in &e.variants {
            self.emit_comments_before(var.span.start, &mut prev_end_line);
            self.push_indent();
            self.format_variant_decl(var);
            self.push_char(',');
            let end_line = self.line_of(var.span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }

        self.emit_comments_before(e.span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_char('}');
    }

    fn format_variant_decl(&mut self, v: &VariantDecl) {
        self.push_str(&v.name);
        match &v.kind {
            VariantKind::Unit => {}
            VariantKind::Tuple(tys) => {
                self.push_char('(');
                for (i, ty) in tys.iter().enumerate() {
                    if i > 0 {
                        self.push_str(", ");
                    }
                    self.format_type(ty);
                }
                self.push_char(')');
            }
            VariantKind::Struct(fields) => {
                if fields.is_empty() && !self.has_comments_inside(v.span) {
                    self.push_str(" {}");
                    return;
                }
                let ok = self.try_inline(v.span, |this| {
                    this.push_str(" { ");
                    for (i, f) in fields.iter().enumerate() {
                        if i > 0 {
                            this.push_str(", ");
                        }
                        this.format_field_decl(f);
                    }
                    this.push_str(" }");
                });
                if !ok {
                    self.push_str(" {\n");
                    self.indent += INDENT_SPACES;
                    let mut prev_end_line = None;
                    for f in fields {
                        self.emit_comments_before(f.span.start, &mut prev_end_line);
                        self.push_indent();
                        self.format_field_decl(f);
                        self.push_char(',');
                        let end_line = self.line_of(f.span.end);
                        self.emit_trailing_comment_on_line(end_line);
                        self.push_char('\n');
                        prev_end_line = Some(end_line);
                    }
                    self.emit_comments_before(v.span.end, &mut prev_end_line);
                    self.indent -= INDENT_SPACES;
                    self.push_indent();
                    self.push_char('}');
                }
            }
        }
    }

    fn format_interface(&mut self, iface: &InterfaceDecl) {
        if iface.is_pub {
            self.push_str("pub ");
        }
        self.push_str("interface ");
        self.push_str(&iface.name);
        self.format_type_params(&iface.type_params);

        if iface.methods.is_empty() && !self.has_comments_inside(iface.span) {
            self.push_str(" {}");
            return;
        }

        self.push_str(" {");
        self.emit_open_brace_comment(iface.span);
        self.push_char('\n');
        self.indent += INDENT_SPACES;

        let mut prev_end_line = None;
        for m in &iface.methods {
            self.emit_comments_before(m.span.start, &mut prev_end_line);
            self.push_indent();
            self.format_fn_sig(m, false);
            let end_line = self.line_of(m.span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }

        self.emit_comments_before(iface.span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_char('}');
    }

    fn format_capability(&mut self, cap: &CapabilityDecl) {
        if cap.is_pub {
            self.push_str("pub ");
        }
        self.push_str("capability ");
        self.push_str(&cap.name);

        if cap.methods.is_empty() && !self.has_comments_inside(cap.span) {
            self.push_str(" {}");
            return;
        }

        self.push_str(" {");
        self.emit_open_brace_comment(cap.span);
        self.push_char('\n');
        self.indent += INDENT_SPACES;

        let mut prev_end_line = None;
        for m in &cap.methods {
            self.emit_comments_before(m.span.start, &mut prev_end_line);
            self.push_indent();
            self.format_fn_sig(m, false);
            let end_line = self.line_of(m.span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }

        self.emit_comments_before(cap.span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_char('}');
    }

    fn format_impl(&mut self, im: &ImplDecl) {
        self.push_str("impl");
        self.format_bounded_type_params(&im.type_params, &im.bounds);
        self.push_char(' ');
        if let Some(iface) = &im.interface {
            self.push_str(iface);
            if !im.interface_type_args.is_empty() {
                self.push_char('<');
                for (i, ty) in im.interface_type_args.iter().enumerate() {
                    if i > 0 {
                        self.push_str(", ");
                    }
                    self.format_type(ty);
                }
                self.push_char('>');
            }
            self.push_str(" for ");
        }
        self.push_str(&im.target);
        if !im.target_args.is_empty() {
            self.push_char('<');
            for (i, ty) in im.target_args.iter().enumerate() {
                if i > 0 {
                    self.push_str(", ");
                }
                self.format_type(ty);
            }
            self.push_char('>');
        }

        if im.methods.is_empty() && im.native.is_empty() && !self.has_comments_inside(im.span) {
            self.push_str(" {}");
            return;
        }

        self.push_str(" {");
        self.emit_open_brace_comment(im.span);
        self.push_char('\n');
        self.indent += INDENT_SPACES;

        let mut members: Vec<(u32, u32, Option<&FnDecl>, &FnSig)> = im
            .methods
            .iter()
            .map(|m| (m.span.start, m.span.end, Some(m), &m.sig))
            .chain(im.native.iter().map(|sig| {
                let end = sig
                    .requires
                    .last()
                    .map_or(sig.span.end, |last| last.span.end);
                (sig.span.start, end, None, sig)
            }))
            .collect();
        members.sort_by_key(|member| member.0);

        let mut prev_end_line = None;
        for (idx, (start, end, method, sig)) in members.into_iter().enumerate() {
            if idx > 0 {
                self.push_char('\n');
                prev_end_line = None;
            }
            let start_line = self.line_of(start);
            self.emit_comments_before(start, &mut prev_end_line);
            if let Some(last_c) = prev_end_line
                && last_c + 1 < start_line
            {
                self.push_char('\n');
            }
            self.push_indent();
            match method {
                Some(m) => self.format_fn_decl(m),
                None => self.format_fn_sig(sig, true),
            }
            let end_line = self.line_of(end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }

        self.emit_comments_before(im.span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_char('}');
    }

    fn format_fn_decl(&mut self, f: &FnDecl) {
        self.format_fn_sig(&f.sig, true);
        if f.sig.requires.is_empty() {
            self.push_char(' ');
        } else {
            self.push_char('\n');
            self.push_indent();
        }
        self.format_block(&f.body, false);
    }

    fn format_requirements(&mut self, sig: &FnSig) {
        self.indent += INDENT_SPACES;
        for requirement in &sig.requires {
            self.push_char('\n');
            self.push_indent();
            self.push_str("requires ");
            self.format_expr(&requirement.condition, true);
            self.push_str(" else \"");
            self.push_str(&escape_double_string(&requirement.message));
            self.push_char('"');
        }
        self.indent -= INDENT_SPACES;
    }

    fn format_fn_sig(&mut self, sig: &FnSig, allow_pub: bool) {
        if allow_pub && sig.is_pub {
            self.push_str("pub ");
        }
        self.push_str("fn ");
        self.push_str(&sig.name);
        self.format_bounded_type_params(&sig.type_params, &sig.bounds);

        let inline_ok = self.try_inline(sig.span, |this| {
            this.push_char('(');
            let mut need_comma = false;
            match sig.receiver {
                Receiver::None => {}
                Receiver::SelfVal => {
                    this.push_str("self");
                    need_comma = true;
                }
                Receiver::MutSelf => {
                    this.push_str("mut self");
                    need_comma = true;
                }
            }
            for p in &sig.params {
                if need_comma {
                    this.push_str(", ");
                }
                this.format_param(p);
                need_comma = true;
            }
            this.push_char(')');
            this.format_fn_ret_and_caps(sig);
        });

        if !inline_ok {
            self.push_str("(\n");
            self.indent += INDENT_SPACES;
            let mut prev_end_line = None;
            match sig.receiver {
                Receiver::None => {}
                Receiver::SelfVal => {
                    self.push_indent();
                    self.push_str("self,\n");
                }
                Receiver::MutSelf => {
                    self.push_indent();
                    self.push_str("mut self,\n");
                }
            }
            for p in &sig.params {
                self.emit_comments_before(p.span.start, &mut prev_end_line);
                self.push_indent();
                self.format_param(p);
                self.push_char(',');
                let end_line = self.line_of(p.span.end);
                self.emit_trailing_comment_on_line(end_line);
                self.push_char('\n');
                prev_end_line = Some(end_line);
            }
            self.indent -= INDENT_SPACES;
            self.push_indent();
            self.push_char(')');
            self.format_fn_ret_and_caps(sig);
        }
        self.format_requirements(sig);
    }

    fn format_fn_ret_and_caps(&mut self, sig: &FnSig) {
        if let Some(ret) = &sig.return_type {
            self.push_str(" -> ");
            self.format_type(ret);
        }
        if !sig.capabilities.is_empty() {
            self.push_str(" !");
            self.push_str(&sig.capabilities.join(", !"));
        }
    }

    fn format_param(&mut self, p: &Param) {
        self.push_str(&p.name);
        self.push_str(": ");
        self.format_type(&p.ty);
        if let Some(def) = &p.default {
            self.push_str(" = ");
            self.format_expr(def, true);
        }
    }

    fn format_test(&mut self, t: &TestDecl) {
        self.push_str("test \"");
        self.push_str(&escape_double_string(&t.name));
        self.push_str("\" ");
        self.format_block(&t.body, false);
    }

    // --- Types ---

    fn format_type(&mut self, ty: &TypeExpr) {
        match ty {
            TypeExpr::Unit(_) => self.push_str("()"),
            TypeExpr::Named { name, args, .. } => {
                self.push_str(name);
                if !args.is_empty() {
                    self.push_char('<');
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            self.push_str(", ");
                        }
                        self.format_type(a);
                    }
                    self.push_char('>');
                }
            }
            TypeExpr::Optional(inner, _) => {
                let needs_parens = matches!(**inner, TypeExpr::Fn { .. });
                if needs_parens {
                    self.push_char('(');
                }
                self.format_type(inner);
                if needs_parens {
                    self.push_char(')');
                }
                self.push_char('?');
            }
            TypeExpr::Tuple(elems, _) => {
                self.push_char('(');
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 {
                        self.push_str(", ");
                    }
                    self.format_type(e);
                }
                self.push_char(')');
            }
            TypeExpr::Fn {
                params,
                ret,
                capabilities,
                ..
            } => {
                self.push_str("fn(");
                for (i, p) in params.iter().enumerate() {
                    if i > 0 {
                        self.push_str(", ");
                    }
                    self.format_type(p);
                }
                self.push_str(") -> ");
                self.format_type(ret);
                if !capabilities.is_empty() {
                    self.push_str(" !");
                    self.push_str(&capabilities.join(", !"));
                }
            }
        }
    }

    // --- Blocks & Statements ---

    fn emit_open_brace_comment(&mut self, span: Span) {
        let open_line = self.line_of(span.start);
        self.emit_trailing_comment_on_line(open_line);
    }

    fn format_block(&mut self, block: &Block, allow_single_line_ctrl: bool) {
        if block.stmts.is_empty() && block.tail.is_none() && !self.has_comments_inside(block.span) {
            self.push_str("{}");
            return;
        }

        if allow_single_line_ctrl
            && block.stmts.is_empty()
            && let Some(tail) = &block.tail
            && matches!(**tail, Expr::Continue(_) | Expr::Break(_))
            && !self.has_comments_inside(block.span)
        {
            self.push_str("{ ");
            self.format_expr(tail, true);
            self.push_str(" }");
            return;
        }

        self.push_char('{');
        self.emit_open_brace_comment(block.span);
        self.push_char('\n');
        self.indent += INDENT_SPACES;

        let mut prev_end_line: Option<usize> = None;

        for (idx, stmt) in block.stmts.iter().enumerate() {
            let s_span = stmt_span(stmt);
            let s_start_line = self.line_of(s_span.start);
            self.emit_comments_before(s_span.start, &mut prev_end_line);
            if let Some(prev) = prev_end_line
                && prev + 1 < s_start_line
            {
                self.push_char('\n');
            }

            let wrap_neg = idx > 0
                && matches!(block.stmts[idx - 1], Stmt::Expr(_))
                && stmt_starts_with_neg(stmt);

            self.push_indent();
            if wrap_neg {
                self.push_char('(');
            }
            self.format_stmt(stmt);
            if wrap_neg {
                self.push_char(')');
            }
            let end_line = self.line_of(s_span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }

        if let Some(tail) = &block.tail {
            let t_span = tail.span();
            let t_start_line = self.line_of(t_span.start);
            self.emit_comments_before(t_span.start, &mut prev_end_line);
            if let Some(prev) = prev_end_line
                && prev + 1 < t_start_line
            {
                self.push_char('\n');
            }

            let wrap_neg = !block.stmts.is_empty()
                && matches!(block.stmts.last(), Some(Stmt::Expr(_)))
                && expr_starts_with_neg(tail);

            self.push_indent();
            if wrap_neg {
                self.push_char('(');
            }
            self.format_expr(tail, true);
            if wrap_neg {
                self.push_char(')');
            }
            let end_line = self.line_of(t_span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }

        self.emit_comments_before(block.span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_char('}');
    }

    fn format_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let {
                pattern,
                ty,
                value,
                else_block,
                ..
            } => {
                self.push_str("let ");
                self.format_pattern(pattern);
                if let Some(t) = ty {
                    self.push_str(": ");
                    self.format_type(t);
                }
                self.push_str(" = ");
                self.format_expr(value, true);
                if let Some(eb) = else_block {
                    self.push_str(" else ");
                    self.format_block(eb, false);
                }
            }
            Stmt::Var {
                name, ty, value, ..
            } => {
                self.push_str("var ");
                self.push_str(name);
                if let Some(t) = ty {
                    self.push_str(": ");
                    self.format_type(t);
                }
                self.push_str(" = ");
                self.format_expr(value, true);
            }
            Stmt::Assign {
                target, op, value, ..
            } => {
                self.format_expr(target, true);
                let op_str = match op {
                    AssignOp::Assign => " = ",
                    AssignOp::AddAssign => " += ",
                    AssignOp::SubAssign => " -= ",
                    AssignOp::MulAssign => " *= ",
                    AssignOp::DivAssign => " /= ",
                };
                self.push_str(op_str);
                self.format_expr(value, true);
            }
            Stmt::Expr(Expr::If {
                cond,
                then_branch,
                else_branch: Some(else_branch),
                span,
            }) if matches!(
                else_branch.as_ref(),
                Expr::Block(block) if block.stmts.is_empty() && block.tail.is_none()
            ) =>
            {
                // The value of a statement is dropped, so an `else {}` behind it does nothing.
                let without_else = Expr::If {
                    cond: cond.clone(),
                    then_branch: then_branch.clone(),
                    else_branch: None,
                    span: *span,
                };
                self.format_expr(&without_else, true);
            }
            Stmt::Expr(expr) => {
                self.format_expr(expr, true);
            }
        }
    }

    // --- Expressions ---

    fn format_expr(&mut self, expr: &Expr, allow_struct_lit: bool) {
        match expr {
            Expr::Unit(_) => self.push_str("()"),
            Expr::Int(v, _) => self.push_str(&v.to_string()),
            Expr::Float(v, _) => {
                let s = v.to_string();
                if s.contains('.') {
                    self.push_str(&s);
                } else {
                    self.push_str(&s);
                    self.push_str(".0");
                }
            }
            Expr::Decimal(s, _) => {
                self.push_str(s);
                self.push_char('d');
            }
            Expr::Bool(b, _) => self.push_str(if *b { "true" } else { "false" }),
            Expr::String(s, span) => self.format_string_lit(s, *span),
            Expr::Interpolated(parts, span) => self.format_interpolated(parts, *span),
            Expr::SelfVal(_) => self.push_str("self"),
            Expr::Ident(name, _) => self.push_str(name),
            Expr::Path(segs, _) => self.push_str(&segs.join("::")),
            Expr::Tuple(elems, span) => {
                if elems.is_empty() {
                    self.push_str("()");
                    return;
                }
                if elems.len() == 1 {
                    let ok = self.try_inline(*span, |this| {
                        this.push_char('(');
                        this.format_expr(&elems[0], true);
                        this.push_str(",)");
                    });
                    if ok {
                        return;
                    }
                } else {
                    let ok = self.try_inline(*span, |this| {
                        this.push_char('(');
                        for (i, e) in elems.iter().enumerate() {
                            if i > 0 {
                                this.push_str(", ");
                            }
                            this.format_expr(e, true);
                        }
                        this.push_char(')');
                    });
                    if ok {
                        return;
                    }
                }
                self.push_str("(\n");
                self.indent += INDENT_SPACES;
                let mut prev_end_line = None;
                for e in elems {
                    let e_span = e.span();
                    self.emit_comments_before(e_span.start, &mut prev_end_line);
                    self.push_indent();
                    self.format_expr(e, true);
                    self.push_char(',');
                    let end_line = self.line_of(e_span.end);
                    self.emit_trailing_comment_on_line(end_line);
                    self.push_char('\n');
                    prev_end_line = Some(end_line);
                }
                self.emit_comments_before(span.end, &mut prev_end_line);
                self.indent -= INDENT_SPACES;
                self.push_indent();
                self.push_char(')');
            }
            Expr::List(elems, span) => {
                if elems.is_empty() && !self.has_comments_inside(*span) {
                    self.push_str("[]");
                    return;
                }
                let ok = self.try_inline(*span, |this| {
                    this.push_char('[');
                    for (i, e) in elems.iter().enumerate() {
                        if i > 0 {
                            this.push_str(", ");
                        }
                        this.format_expr(e, true);
                    }
                    this.push_char(']');
                });
                if !ok {
                    self.push_str("[\n");
                    self.indent += INDENT_SPACES;
                    let mut prev_end_line = None;
                    for e in elems {
                        let e_span = e.span();
                        self.emit_comments_before(e_span.start, &mut prev_end_line);
                        self.push_indent();
                        self.format_expr(e, true);
                        self.push_char(',');
                        let end_line = self.line_of(e_span.end);
                        self.emit_trailing_comment_on_line(end_line);
                        self.push_char('\n');
                        prev_end_line = Some(end_line);
                    }
                    self.emit_comments_before(span.end, &mut prev_end_line);
                    self.indent -= INDENT_SPACES;
                    self.push_indent();
                    self.push_char(']');
                }
            }
            Expr::Map(entries, span) => {
                if entries.is_empty() && !self.has_comments_inside(*span) {
                    self.push_str("{}");
                    return;
                }
                let ok = self.try_inline(*span, |this| {
                    this.push_char('{');
                    for (i, (k, v)) in entries.iter().enumerate() {
                        if i > 0 {
                            this.push_str(", ");
                        }
                        this.format_expr(k, true);
                        this.push_str(": ");
                        this.format_expr(v, true);
                    }
                    this.push_char('}');
                });
                if !ok {
                    self.push_str("{\n");
                    self.indent += INDENT_SPACES;
                    let mut prev_end_line = None;
                    for (k, v) in entries {
                        let k_span = k.span();
                        let v_span = v.span();
                        self.emit_comments_before(k_span.start, &mut prev_end_line);
                        self.push_indent();
                        self.format_expr(k, true);
                        self.push_str(": ");
                        self.format_expr(v, true);
                        self.push_char(',');
                        let end_line = self.line_of(v_span.end);
                        self.emit_trailing_comment_on_line(end_line);
                        self.push_char('\n');
                        prev_end_line = Some(end_line);
                    }
                    self.emit_comments_before(span.end, &mut prev_end_line);
                    self.indent -= INDENT_SPACES;
                    self.push_indent();
                    self.push_char('}');
                }
            }
            Expr::StructLit {
                path,
                type_args,
                spread,
                fields,
                span,
            } => {
                if !allow_struct_lit {
                    self.push_char('(');
                }
                self.push_str(&path.join("::"));
                if !type_args.is_empty() {
                    self.push_char('<');
                    for (i, ty) in type_args.iter().enumerate() {
                        if i > 0 {
                            self.push_str(", ");
                        }
                        self.format_type(ty);
                    }
                    self.push_char('>');
                }
                if spread.is_none() && fields.is_empty() && !self.has_comments_inside(*span) {
                    self.push_str(" {}");
                } else {
                    let ok = self.try_inline(*span, |this| {
                        this.push_str(" { ");
                        let mut need_comma = false;
                        if let Some(sp) = spread {
                            this.push_str("...");
                            this.format_expr(sp, true);
                            need_comma = true;
                        }
                        for f in fields {
                            if need_comma {
                                this.push_str(", ");
                            }
                            this.push_str(&f.name);
                            this.push_str(": ");
                            this.format_expr(&f.value, true);
                            need_comma = true;
                        }
                        this.push_str(" }");
                    });
                    if !ok {
                        self.push_str(" {\n");
                        self.indent += INDENT_SPACES;
                        let mut prev_end_line = None;
                        if let Some(sp) = spread {
                            let sp_span = sp.span();
                            self.emit_comments_before(sp_span.start, &mut prev_end_line);
                            self.push_indent();
                            self.push_str("...");
                            self.format_expr(sp, true);
                            self.push_char(',');
                            let end_line = self.line_of(sp_span.end);
                            self.emit_trailing_comment_on_line(end_line);
                            self.push_char('\n');
                            prev_end_line = Some(end_line);
                        }
                        for f in fields {
                            self.emit_comments_before(f.span.start, &mut prev_end_line);
                            self.push_indent();
                            self.push_str(&f.name);
                            self.push_str(": ");
                            self.format_expr(&f.value, true);
                            self.push_char(',');
                            let end_line = self.line_of(f.span.end);
                            self.emit_trailing_comment_on_line(end_line);
                            self.push_char('\n');
                            prev_end_line = Some(end_line);
                        }
                        self.emit_comments_before(span.end, &mut prev_end_line);
                        self.indent -= INDENT_SPACES;
                        self.push_indent();
                        self.push_char('}');
                    }
                }
                if !allow_struct_lit {
                    self.push_char(')');
                }
            }
            Expr::Unary {
                op, expr: inner, ..
            } => {
                match op {
                    UnaryOp::Neg => self.push_char('-'),
                    UnaryOp::Not => self.push_char('!'),
                }
                let needs_parens = matches!(
                    **inner,
                    Expr::Binary { .. }
                        | Expr::Range { .. }
                        | Expr::Unary { .. }
                        | Expr::Return(_, _)
                );
                if needs_parens {
                    self.push_char('(');
                }
                self.format_expr(inner, allow_struct_lit);
                if needs_parens {
                    self.push_char(')');
                }
            }
            Expr::Binary { op, lhs, rhs, .. } => {
                let p = binop_prec(*op);
                let is_right_assoc = matches!(op, BinOp::NullCoalesce);

                let lhs_parens = match lhs.as_ref() {
                    Expr::Binary { op: lop, .. } => {
                        let lp = binop_prec(*lop);
                        if is_right_assoc { lp <= p } else { lp < p }
                    }
                    Expr::Range { .. } | Expr::Return(_, _) => true,
                    _ => false,
                };
                if lhs_parens {
                    self.push_char('(');
                }
                self.format_expr(lhs, allow_struct_lit && !lhs_parens);
                if lhs_parens {
                    self.push_char(')');
                }

                self.push_char(' ');
                self.push_str(binop_str(*op));
                self.push_char(' ');

                let rhs_parens = match rhs.as_ref() {
                    Expr::Binary { op: rop, .. } => {
                        let rp = binop_prec(*rop);
                        if is_right_assoc { rp < p } else { rp <= p }
                    }
                    Expr::Range { .. } | Expr::Return(_, _) => true,
                    _ => false,
                };
                if rhs_parens {
                    self.push_char('(');
                }
                self.format_expr(rhs, allow_struct_lit && !rhs_parens);
                if rhs_parens {
                    self.push_char(')');
                }
            }
            Expr::Range { start, end, .. } => {
                self.format_range_bound(start, allow_struct_lit);
                self.push_str("..");
                self.format_range_bound(end, allow_struct_lit);
            }
            Expr::Field {
                base,
                field,
                optional,
                ..
            } => {
                self.format_postfix_base(base, allow_struct_lit);
                self.push_str(if *optional { "?." } else { "." });
                self.push_str(field);
            }
            Expr::Index { base, index, .. } => {
                self.format_postfix_base(base, allow_struct_lit);
                self.push_char('[');
                self.format_expr(index, true);
                self.push_char(']');
            }
            Expr::Call {
                callee,
                type_args,
                args,
                span,
            } => {
                self.format_postfix_base(callee, allow_struct_lit);
                self.format_call_type_args(type_args);
                self.format_call_args(args, *span);
            }
            Expr::MethodCall {
                receiver,
                method,
                optional,
                type_args,
                args,
                span,
            } => {
                self.format_postfix_base(receiver, allow_struct_lit);
                self.push_str(if *optional { "?." } else { "." });
                self.push_str(method);
                self.format_call_type_args(type_args);
                self.format_call_args(args, *span);
            }
            Expr::Try(inner, _) => {
                self.format_postfix_base(inner, allow_struct_lit);
                self.push_char('?');
            }
            Expr::Block(b) => self.format_block(b, false),
            Expr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.push_str("if ");
                self.format_expr(cond, false);
                self.push_char(' ');
                self.format_block(then_branch, else_branch.is_none());
                if let Some(eb) = else_branch {
                    self.push_str(" else ");
                    match eb.as_ref() {
                        Expr::If { .. } => self.format_expr(eb, true),
                        Expr::Block(b) => self.format_block(b, false),
                        other => self.format_expr(other, true),
                    }
                }
            }
            Expr::For {
                binding,
                iter,
                body,
                ..
            } => {
                self.push_str("for ");
                self.format_pattern(binding);
                self.push_str(" in ");
                self.format_expr(iter, false);
                self.push_char(' ');
                self.format_block(body, false);
            }
            Expr::Match {
                scrutinee,
                arms,
                span,
            } => {
                self.push_str("match ");
                self.format_expr(scrutinee, false);
                if arms.is_empty() && !self.has_comments_inside(*span) {
                    self.push_str(" {}");
                    return;
                }
                self.push_str(" {");
                self.emit_open_brace_comment(*span);
                self.push_char('\n');
                self.indent += INDENT_SPACES;

                let mut prev_end_line = None;
                for arm in arms {
                    let start_line = self.line_of(arm.span.start);
                    self.emit_comments_before(arm.span.start, &mut prev_end_line);
                    if let Some(prev) = prev_end_line
                        && prev + 1 < start_line
                    {
                        self.push_char('\n');
                    }

                    self.push_indent();
                    self.format_pattern(&arm.pattern);
                    if let Some(guard) = &arm.guard {
                        self.push_str(" if ");
                        self.format_expr(guard, true);
                    }
                    self.push_str(" => ");
                    self.format_expr(&arm.body, true);
                    if !matches!(arm.body, Expr::Block(_)) {
                        self.push_char(',');
                    }
                    let end_line = self.line_of(arm.span.end);
                    self.emit_trailing_comment_on_line(end_line);
                    self.push_char('\n');
                    prev_end_line = Some(end_line);
                }

                self.emit_comments_before(span.end, &mut prev_end_line);
                self.indent -= INDENT_SPACES;
                self.push_indent();
                self.push_char('}');
            }
            Expr::Closure {
                params,
                return_type,
                capabilities,
                body,
                span,
            } => {
                let inline_ok = body.stmts.is_empty()
                    && body.tail.is_some()
                    && self.try_inline(*span, |this| {
                        this.format_closure_sig(params, return_type, capabilities);
                        this.push_str(" { ");
                        if let Some(tail) = &body.tail {
                            this.format_expr(tail, true);
                        }
                        this.push_str(" }");
                    });
                if !inline_ok {
                    self.format_closure_sig(params, return_type, capabilities);
                    self.push_char(' ');
                    self.format_block(body, false);
                }
            }
            Expr::Mock {
                capability,
                arms,
                body,
                span,
            } => {
                self.push_str("mock ");
                self.format_mock_clause(capability, arms, *span);

                // `mock A { ... }, B { ... } in { ... }` is the one way to write a mock whose
                // body is only another mock.
                let mut current_body = body;
                while current_body.stmts.is_empty()
                    && let Some(tail) = &current_body.tail
                    && let Expr::Mock {
                        capability: next_cap,
                        arms: next_arms,
                        body: next_body,
                        span: next_span,
                    } = tail.as_ref()
                {
                    self.push_str(", ");
                    self.format_mock_clause(next_cap, next_arms, *next_span);
                    current_body = next_body;
                }

                self.push_str(" in ");
                self.format_block(current_body, false);
            }
            Expr::Html(el) => self.format_html_element(el),
            Expr::Return(val, _) => {
                self.push_str("return");
                if let Some(v) = val {
                    self.push_char(' ');
                    self.format_expr(v, true);
                }
            }
            Expr::Break(_) => self.push_str("break"),
            Expr::Continue(_) => self.push_str("continue"),
        }
    }

    /// A range binds looser than arithmetic and tighter than everything else
    /// with two operands, so only arithmetic goes into a bound without
    /// parentheses.
    fn format_range_bound(&mut self, bound: &Expr, allow_struct_lit: bool) {
        let needs_parens = match bound {
            Expr::Binary { op, .. } => binop_prec(*op) < binop_prec(BinOp::Add),
            Expr::Range { .. } | Expr::Return(_, _) => true,
            _ => false,
        };
        if needs_parens {
            self.push_char('(');
            self.format_expr(bound, true);
            self.push_char(')');
        } else {
            self.format_expr(bound, allow_struct_lit);
        }
    }

    fn format_postfix_base(&mut self, base: &Expr, allow_struct_lit: bool) {
        let needs_parens = matches!(
            base,
            Expr::Unary { .. }
                | Expr::Binary { .. }
                | Expr::Range { .. }
                | Expr::Return(_, _)
                | Expr::If { .. }
                | Expr::For { .. }
                | Expr::Match { .. }
                | Expr::Closure { .. }
                | Expr::Mock { .. }
        );
        if needs_parens {
            self.push_char('(');
            self.format_expr(base, true);
            self.push_char(')');
        } else {
            self.format_expr(base, allow_struct_lit);
        }
    }

    fn format_call_type_args(&mut self, type_args: &[TypeExpr]) {
        if !type_args.is_empty() {
            self.push_char('<');
            for (i, ty) in type_args.iter().enumerate() {
                if i > 0 {
                    self.push_str(", ");
                }
                self.format_type(ty);
            }
            self.push_char('>');
        }
    }

    fn format_call_args(&mut self, args: &[CallArg], call_span: Span) {
        if args.is_empty() && !self.has_comments_inside(call_span) {
            self.push_str("()");
            return;
        }

        let inline_ok = self.try_inline(call_span, |this| {
            this.push_char('(');
            for (i, arg) in args.iter().enumerate() {
                if i > 0 {
                    this.push_str(", ");
                }
                this.format_call_arg(arg);
            }
            this.push_char(')');
        });
        if inline_ok {
            return;
        }

        // Hug single collection / struct / closure / nested single-hug call args: `Ok([...])`
        if args.len() == 1
            && args[0].label.is_none()
            && is_huggable_arg(&args[0].value)
            && !self.has_comments_between(call_span.start, args[0].span.start)
            && !self.has_comments_between(args[0].span.end, call_span.end)
        {
            self.push_char('(');
            self.format_expr(&args[0].value, true);
            self.push_char(')');
            return;
        }

        // Single multiline `"""..."""` string argument: indent without trailing comma
        if args.len() == 1
            && args[0].label.is_none()
            && matches!(args[0].value, Expr::String(_, _) | Expr::Interpolated(_, _))
            && !self.has_comments_between(call_span.start, args[0].span.start)
            && !self.has_comments_between(args[0].span.end, call_span.end)
        {
            self.push_str("(\n");
            self.indent += INDENT_SPACES;
            self.push_indent();
            self.format_call_arg(&args[0]);
            self.push_char(',');
            let end_line = self.line_of(args[0].span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            self.indent -= INDENT_SPACES;
            self.push_indent();
            self.push_char(')');
            return;
        }

        self.push_str("(\n");
        self.indent += INDENT_SPACES;
        let mut prev_end_line = None;
        for arg in args {
            self.emit_comments_before(arg.span.start, &mut prev_end_line);
            self.push_indent();
            self.format_call_arg(arg);
            self.push_char(',');
            let end_line = self.line_of(arg.span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }
        self.emit_comments_before(call_span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_char(')');
    }

    fn has_comments_between(&self, start: u32, end: u32) -> bool {
        self.comments[self.cursor..]
            .iter()
            .take_while(|c| c.start < end)
            .any(|c| c.start >= start)
    }

    fn format_call_arg(&mut self, arg: &CallArg) {
        if let Some(lbl) = &arg.label {
            self.push_str(lbl);
            self.push_str(": ");
        }
        self.format_expr(&arg.value, true);
    }

    fn format_closure_sig(
        &mut self,
        params: &[ClosureParam],
        return_type: &Option<TypeExpr>,
        capabilities: &[String],
    ) {
        self.push_str("fn(");
        for (i, p) in params.iter().enumerate() {
            if i > 0 {
                self.push_str(", ");
            }
            self.push_str(&p.name);
            if let Some(ty) = &p.ty {
                self.push_str(": ");
                self.format_type(ty);
            }
        }
        self.push_char(')');
        if let Some(ret) = return_type {
            self.push_str(" -> ");
            self.format_type(ret);
        }
        if !capabilities.is_empty() {
            self.push_str(" !");
            self.push_str(&capabilities.join(", !"));
        }
    }

    fn format_mock_clause(&mut self, capability: &str, arms: &[MockArm], clause_span: Span) {
        self.push_str(capability);
        if arms.is_empty() && !self.has_comments_inside(clause_span) {
            self.push_str(" {}");
            return;
        }
        self.push_str(" {\n");
        self.indent += INDENT_SPACES;

        let mut prev_end_line = None;
        for arm in arms {
            let start_line = self.line_of(arm.span.start);
            self.emit_comments_before(arm.span.start, &mut prev_end_line);
            if let Some(prev) = prev_end_line
                && prev + 1 < start_line
            {
                self.push_char('\n');
            }

            self.push_indent();
            self.push_str(&arm.method);
            self.push_char('(');
            self.push_str(&arm.params.join(", "));
            self.push_str(") => ");
            self.format_expr(&arm.body, true);
            let end_line = self.line_of(arm.span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }

        self.emit_comments_before(clause_span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_char('}');
    }

    // --- Strings ---

    fn format_string_lit(&mut self, s: &str, span: Span) {
        let was_triple = self
            .src
            .get(span.start as usize..span.end as usize)
            .is_some_and(|raw| raw.starts_with("\"\"\""));

        if was_triple || s.contains('\n') {
            self.format_triple_string_lit(s);
        } else {
            self.push_char('"');
            self.push_str(&escape_double_string(s));
            self.push_char('"');
        }
    }

    fn format_triple_string_lit(&mut self, s: &str) {
        self.push_str("\"\"\"\n");
        let escaped = escape_triple_string(s);
        for line in escaped.split('\n') {
            if !line.is_empty() {
                self.push_indent();
                self.push_str(line);
            }
            self.push_char('\n');
        }
        self.push_indent();
        self.push_str("\"\"\"");
    }

    fn format_interpolated(&mut self, parts: &[InterpPart], span: Span) {
        let has_newline_lit = parts.iter().any(|p| match p {
            InterpPart::Literal(s) => s.contains('\n'),
            InterpPart::Expr(_) => false,
        });
        let was_triple = self
            .src
            .get(span.start as usize..span.end as usize)
            .is_some_and(|raw| raw.starts_with("\"\"\""));
        let has_quotes_in_lit = parts.iter().any(|p| match p {
            InterpPart::Literal(s) => s.contains('"'),
            InterpPart::Expr(_) => false,
        });

        // Lexer's interpolated triple-quoted path does `dedented.replace('"', "\\\"")`,
        // so avoid triple-quoted interpolated output if a literal part contains `"`.
        if (was_triple || has_newline_lit) && has_newline_lit && !has_quotes_in_lit {
            self.push_str("\"\"\"\n");
            self.push_indent();
            for part in parts {
                match part {
                    InterpPart::Literal(s) => {
                        let esc = escape_triple_string(s);
                        let mut first = true;
                        for line in esc.split('\n') {
                            if !first {
                                self.push_char('\n');
                                if !line.is_empty() {
                                    self.push_indent();
                                }
                            }
                            self.push_str(line);
                            first = false;
                        }
                    }
                    InterpPart::Expr(e) => {
                        self.push_str("${");
                        self.format_expr(e, true);
                        self.push_char('}');
                    }
                }
            }
            self.push_char('\n');
            self.push_indent();
            self.push_str("\"\"\"");
        } else {
            self.push_char('"');
            for part in parts {
                match part {
                    InterpPart::Literal(s) => self.push_str(&escape_double_string(s)),
                    InterpPart::Expr(e) => {
                        self.push_str("${");
                        self.format_expr(e, true);
                        self.push_char('}');
                    }
                }
            }
            self.push_char('"');
        }
    }

    // --- `<Html>` Elements ---

    fn format_html_element(&mut self, el: &HtmlElement) {
        self.push_char('<');
        self.push_str(&el.tag);
        for attr in el
            .attrs
            .iter()
            .filter(|attr| !matches!(attr.value, Expr::Bool(false, _)))
        {
            self.push_char(' ');
            self.format_html_attr(attr);
        }

        if el.children.is_empty() && !self.has_comments_inside(el.span) {
            self.push_str(" />");
            return;
        }

        self.push_char('>');

        let has_element_child = el
            .children
            .iter()
            .any(|c| matches!(c, HtmlChild::Element(_)));

        let inline_ok = !has_element_child
            && self.try_inline(el.span, |this| {
                for child in &el.children {
                    this.format_html_child(child);
                }
                this.push_str("</");
                this.push_str(&el.tag);
                this.push_char('>');
            });

        if inline_ok {
            return;
        }

        self.push_char('\n');
        self.indent += INDENT_SPACES;
        let mut prev_end_line = None;
        for child in &el.children {
            let c_span = html_child_span(child);
            self.emit_comments_before(c_span.start, &mut prev_end_line);
            self.push_indent();
            self.format_html_child(child);
            let end_line = self.line_of(c_span.end);
            self.emit_trailing_comment_on_line(end_line);
            self.push_char('\n');
            prev_end_line = Some(end_line);
        }
        self.emit_comments_before(el.span.end, &mut prev_end_line);
        self.indent -= INDENT_SPACES;
        self.push_indent();
        self.push_str("</");
        self.push_str(&el.tag);
        self.push_char('>');
    }

    fn format_html_attr(&mut self, attr: &HtmlAttr) {
        if matches!(attr.value, Expr::Bool(true, _)) {
            self.push_str(&attr.name);
            return;
        }

        self.push_str(&attr.name);
        self.push_char('=');
        match &attr.value {
            Expr::String(s, sp) => self.format_string_lit(s, *sp),
            Expr::Interpolated(parts, sp) => self.format_interpolated(parts, *sp),
            other => {
                self.push_str("${");
                self.format_expr(other, true);
                self.push_char('}');
            }
        }
    }

    fn format_html_child(&mut self, child: &HtmlChild) {
        match child {
            HtmlChild::Text(s, sp) => self.format_string_lit(s, *sp),
            HtmlChild::Element(el) => self.format_html_element(el),
            HtmlChild::Expr(expr) => match expr {
                Expr::Interpolated(parts, sp) => self.format_interpolated(parts, *sp),
                Expr::String(s, sp) => self.format_string_lit(s, *sp),
                other => {
                    self.push_str("${");
                    self.format_expr(other, true);
                    self.push_char('}');
                }
            },
        }
    }

    // --- Patterns ---

    fn format_pattern(&mut self, pat: &Pattern) {
        match pat {
            Pattern::Wildcard(_) => self.push_char('_'),
            Pattern::Ident(name, _) => self.push_str(name),
            Pattern::Literal(expr) => self.format_expr(expr, true),
            Pattern::Tuple(elems, _) => {
                self.push_char('(');
                for (i, e) in elems.iter().enumerate() {
                    if i > 0 {
                        self.push_str(", ");
                    }
                    self.format_pattern(e);
                }
                if elems.len() == 1 {
                    self.push_char(',');
                }
                self.push_char(')');
            }
            Pattern::List {
                elements, has_rest, ..
            } => {
                self.push_char('[');
                for (i, e) in elements.iter().enumerate() {
                    if i > 0 {
                        self.push_str(", ");
                    }
                    self.format_pattern(e);
                }
                if *has_rest {
                    if !elements.is_empty() {
                        self.push_str(", ");
                    }
                    self.push_str("..");
                }
                self.push_char(']');
            }
            Pattern::Variant { path, kind, .. } => {
                self.push_str(&path.join("::"));
                match kind {
                    VariantPatternKind::Unit => {}
                    VariantPatternKind::Tuple(args) => {
                        self.push_char('(');
                        for (i, a) in args.iter().enumerate() {
                            if i > 0 {
                                self.push_str(", ");
                            }
                            self.format_pattern(a);
                        }
                        self.push_char(')');
                    }
                    VariantPatternKind::Struct { fields } => {
                        self.push_str(" { ");
                        let mut need_comma = false;
                        for f in fields {
                            if need_comma {
                                self.push_str(", ");
                            }
                            self.push_str(&f.name);
                            if let Some(p) = &f.pattern {
                                self.push_str(": ");
                                self.format_pattern(p);
                            }
                            need_comma = true;
                        }
                        self.push_str(" }");
                    }
                }
            }
        }
    }
}

fn item_span(item: &Item) -> Span {
    match item {
        Item::Use(u) => u.span,
        Item::Struct(s) => s.span,
        Item::Enum(e) => e.span,
        Item::Interface(i) => i.span,
        Item::Impl(im) => im.span,
        Item::Capability(c) => c.span,
        Item::Const(c) => c.span,
        Item::Fn(f) => f.span,
        Item::FnSig(sig) => sig.span,
        Item::Test(t) => t.span,
    }
}

fn stmt_span(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Let { span, .. } | Stmt::Var { span, .. } | Stmt::Assign { span, .. } => *span,
        Stmt::Expr(e) => e.span(),
    }
}

fn html_child_span(child: &HtmlChild) -> Span {
    match child {
        HtmlChild::Text(_, sp) => *sp,
        HtmlChild::Element(el) => el.span,
        HtmlChild::Expr(e) => e.span(),
    }
}

fn stmt_starts_with_neg(stmt: &Stmt) -> bool {
    match stmt {
        Stmt::Expr(e) => expr_starts_with_neg(e),
        Stmt::Assign { target, .. } => expr_starts_with_neg(target),
        Stmt::Let { .. } | Stmt::Var { .. } => false,
    }
}

fn expr_starts_with_neg(expr: &Expr) -> bool {
    match expr {
        Expr::Unary {
            op: UnaryOp::Neg, ..
        } => true,
        Expr::Binary { lhs, .. } | Expr::Range { start: lhs, .. } => expr_starts_with_neg(lhs),
        Expr::Field { base, .. } | Expr::Index { base, .. } | Expr::Try(base, _) => {
            expr_starts_with_neg(base)
        }
        Expr::Call { callee, .. } => expr_starts_with_neg(callee),
        Expr::MethodCall { receiver, .. } => expr_starts_with_neg(receiver),
        _ => false,
    }
}

fn is_huggable_arg(expr: &Expr) -> bool {
    match expr {
        Expr::List(_, _) | Expr::Map(_, _) | Expr::StructLit { .. } | Expr::Closure { .. } => true,
        Expr::Call { args, .. } if args.len() == 1 && args[0].label.is_none() => {
            is_huggable_arg(&args[0].value)
        }
        _ => false,
    }
}

fn binop_prec(op: BinOp) -> u8 {
    match op {
        BinOp::NullCoalesce => 1,
        BinOp::Or => 2,
        BinOp::And => 3,
        BinOp::Eq | BinOp::NotEq => 4,
        BinOp::Lt | BinOp::LtEq | BinOp::Gt | BinOp::GtEq => 5,
        BinOp::Add | BinOp::Sub => 6,
        BinOp::Mul | BinOp::Div | BinOp::Rem => 7,
    }
}

fn binop_str(op: BinOp) -> &'static str {
    match op {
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
    }
}

fn escape_double_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            other => out.push(other),
        }
    }
    out
}

fn escape_triple_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    let mut consecutive_quotes = 0usize;
    while let Some(c) = chars.next() {
        if c == '"' {
            consecutive_quotes += 1;
            if consecutive_quotes == 3 {
                out.push_str("\\\"");
                consecutive_quotes = 0;
            } else {
                out.push('"');
            }
            continue;
        }
        consecutive_quotes = 0;
        match c {
            '\\' => out.push_str("\\\\"),
            '\r' => out.push_str("\\r"),
            '$' if chars.peek() == Some(&'{') => out.push_str("\\$"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_of_one_name_is_written_with_braces() {
        assert_eq!(
            format_source("use std/http::Response\n").unwrap(),
            "use std/http::{Response}\n"
        );
    }

    #[test]
    fn every_effect_is_written_with_its_own_mark() {
        let src = "fn tick(run: fn(Int) -> Int !Clock, Log) -> Int !Clock, Log {\n    let stamp = fn() -> Int !Clock, Log { 1 }\n    run(stamp())\n}\n";
        let formatted = assert_idempotent(src);
        assert_eq!(formatted.matches("!Clock, !Log").count(), 3, "{formatted}");
    }

    fn comment_texts(src: &str) -> Vec<String> {
        extract_comments(src).into_iter().map(|c| c.text).collect()
    }

    const COMMENTED: &str = r#"/* header */
use std/http::{Response}

/* about the struct */
struct Point {
    x: Int, /* the x */
    /* before y */
    y: Int,
}

fn area(w: Int /* width */, h: Int) -> Int {
    /* first */
    let a = w * /* inside */ h // tail
    let items = [
        1, /* one */
        2,
    ]
    /* several
       lines */
    match a {
        /* arm */
        0 => 0, /* zero */
        _ => a,
    }
}

fn empty() {
    /* only this */
}
/* end */
"#;

    #[test]
    fn block_comments_survive_formatting() {
        let formatted = format_source(COMMENTED).unwrap();
        assert_eq!(
            comment_texts(&formatted),
            comment_texts(COMMENTED),
            "{formatted}"
        );
        assert_eq!(
            formatted.matches("/*").count(),
            COMMENTED.matches("/*").count()
        );
    }

    #[test]
    fn block_comment_stays_at_the_end_of_its_line() {
        let formatted = format_source("struct P {\n    x: Int, /* the x */\n}\n").unwrap();
        assert_eq!(formatted, "struct P {\n    x: Int, /* the x */\n}\n");
    }

    #[test]
    fn block_comment_inside_an_expression_is_kept() {
        let formatted =
            format_source("fn f(w: Int, h: Int) -> Int {\n    w * /* inside */ h\n}\n").unwrap();
        assert!(formatted.contains("/* inside */"), "{formatted}");
    }

    #[test]
    fn formatting_block_comments_twice_changes_nothing() {
        let once = format_source(COMMENTED).unwrap();
        assert_eq!(format_source(&once).unwrap(), once);
    }

    #[test]
    fn formatted_program_with_block_comments_still_means_the_same() {
        let formatted = format_source(COMMENTED).unwrap();
        let (before, _) = rsc_parser::parse_source(0, COMMENTED);
        let (after, diagnostics) = rsc_parser::parse_source(0, &formatted);
        assert!(diagnostics.is_empty(), "{formatted}");
        assert_eq!(before.items.len(), after.items.len());
    }

    fn rsx_files_under(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().is_some_and(|name| name != "target") {
                    rsx_files_under(&path, out);
                }
            } else if path.extension().is_some_and(|ext| ext == "rsx") {
                out.push(path);
            }
        }
    }

    #[test]
    fn formatting_keeps_every_comment_of_the_examples_and_conformance_programs() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        rsx_files_under(&root.join("examples"), &mut files);
        rsx_files_under(&root.join("crates/conformance"), &mut files);
        assert!(files.len() > 50, "found only {} files", files.len());
        let mut lost = Vec::new();
        for file in files {
            let src = std::fs::read_to_string(&file).unwrap();
            let Ok(formatted) = format_source(&src) else {
                continue;
            };
            if comment_texts(&formatted) != comment_texts(&src) {
                lost.push(file.display().to_string());
            }
        }
        assert_eq!(lost, Vec::<String>::new());
    }

    fn assert_idempotent(src: &str) -> String {
        let formatted = format_source(src).expect("initial format_source should succeed");
        let (_, diags) = rsc_parser::parse_source(0, &formatted);
        assert!(
            diags.is_empty(),
            "formatted output had parse errors:\n{formatted}\n{diags:#?}"
        );
        let formatted_twice =
            format_source(&formatted).expect("second format_source should succeed");
        assert_eq!(
            formatted, formatted_twice,
            "formatter is not idempotent!\n--- FIRST ---\n{formatted}\n--- SECOND ---\n{formatted_twice}"
        );
        formatted
    }

    #[test]
    fn keeps_functions_without_a_body_in_a_leaf_contract() {
        let messy = "pub   fn slugify( title:String )->String\n\n\n// counts per process\npub capability Slug {\n fn unique(title: String) -> String !Slug\n}\npub fn words(title: String, limit: Int = 3) -> List<String>\n";

        let out = assert_idempotent(messy);

        assert_eq!(
            out,
            "pub fn slugify(title: String) -> String\n\n// counts per process\npub capability Slug {\n    fn unique(title: String) -> String\n}\n\npub fn words(title: String, limit: Int = 3) -> List<String>\n"
        );
    }

    #[test]
    fn returns_err_on_invalid_syntax_without_clobbering() {
        let bad = "pub fn broken( { let = }";
        let res = format_source(bad);
        assert!(res.is_err());
        assert!(!res.unwrap_err().is_empty());
    }

    #[test]
    fn formats_use_declarations_structs_enums_interfaces_and_capabilities() {
        let messy = r#"
// Header comment
use std/http::{Response, Request, Http, Method};
use std/sql::{Sql};

pub struct Degree { pub id: Int, pub code: String, pub years: Int = 3 }

pub enum Status { Pending, Paid { receipt_id: String }, Failed(Int, String) }

pub interface Mailer {
    pub fn send(self, to: String) -> Result<Int, Error> !Http;
    fn ping(self) -> Bool;
}

pub capability Sql {
    pub fn query<T>(sql: String, params: List<Int> = []) -> Result<List<T>, String>;
}

pub struct Empty {}
"#;
        let expected = r#"// Header comment
use std/http::{Http, Method, Request, Response}
use std/sql::{Sql}

pub struct Degree {
    pub id: Int,
    pub code: String,
    pub years: Int = 3,
}

pub enum Status {
    Pending,
    Paid { receipt_id: String },
    Failed(Int, String),
}

pub interface Mailer {
    fn send(self, to: String) -> Result<Int, Error> !Http
    fn ping(self) -> Bool
}

pub capability Sql {
    fn query<T>(sql: String, params: List<Int> = []) -> Result<List<T>, String>
}

pub struct Empty {}
"#;
        let out = assert_idempotent(messy);
        assert_eq!(out, expected);
    }

    #[test]
    fn formats_messy_code_with_comments_statements_precedence_and_blank_lines() {
        let messy = r#"
// File top comment

// Function doc
pub fn compute(a: Int, b: Int) -> Int !Sql {
let x = (a + b) * (b - a); // trailing math comment
var y: Int = a + b * 2;


// Comment before if
if x > 0 && !(y == 0 || a < 0) {
y += 1;
} else if x == 0 {
return 0;
} else {
y -= 1;
}
let Some(n) = Int.parse("42") else { return -1 }
y + n
}
"#;
        let out = assert_idempotent(messy);
        assert!(out.contains("// File top comment\n\n// Function doc\npub fn compute"));
        assert!(out.contains("let x = (a + b) * (b - a) // trailing math comment\n"));
        assert!(out.contains("var y: Int = a + b * 2\n\n    // Comment before if\n"));
        assert!(!out.contains(';'));
        assert!(out.contains("if x > 0 && !(y == 0 || a < 0) {"));
        assert!(out.contains("let Some(n) = Int.parse(\"42\") else {\n        return -1\n    }"));
    }

    #[test]
    fn preserves_comments_inside_strings_without_false_positives() {
        let src = r#"
// real comment
pub fn greet(name: String) -> String {
    let url = "https://example.com//not-a-comment"
    let s = "hello // ${name /* inner */} // still string"
    let sql = """
        -- SQL comment
        SELECT '// not a comment'
        FROM t
        """
    "${url} ${s} ${sql}"
}
"#;
        let out = assert_idempotent(src);
        assert!(out.contains("\"https://example.com//not-a-comment\""));
        assert!(out.contains("\"hello // ${name} // still string\""));
        assert!(out.contains("SELECT '// not a comment'"));
    }

    #[test]
    fn formats_html_match_mock_closures_and_multiline_strings() {
        let messy = r#"use std/list


pub fn View(items: List<String>, active: Bool) -> Html {
<div class="card" data-count=${"${items.len()}"}>
<h1>"Title"</h1>
<br />
<input disabled />
${for x in items {
if x == "" { continue }
<span>${x}</span>
}}
</div>
}

pub fn handle(v: Int?) -> Int {
let base = v ?? 10
let doubled = [1, 2, 3].sort_by_key(fn(x: Int) { x * 2 })
match base {
0 => 1,
n if n > 10 => {
let r = n + 1
r
},
_ => base,
}
}

test "mock and multiline sql" {
mock Sql {
query(sql, _params) => {
let q = """
    SELECT id
    FROM degree
    """
Ok([q])
}
} in {
let f = 3.0
let d = 19.99d
let t = (1, 2)
assert_eq(f, 3.0)
}
}
"#;
        let out = assert_idempotent(messy);
        assert!(out.contains("<h1>\"Title\"</h1>"));
        assert!(out.contains("<br />"));
        assert!(out.contains("<input disabled />"));
        assert!(out.contains("fn(x: Int) { x * 2 }"));
        assert!(out.contains("let f = 3.0"));
        assert!(out.contains("let d = 19.99d"));
        assert!(out.contains("let t = (1, 2)"));
        assert!(out.contains(
            "let q = \"\"\"\n            SELECT id\n            FROM degree\n            \"\"\""
        ));
    }

    #[test]
    fn formats_impl_blocks_precedence_struct_spread_and_edge_cases() {
        let src = r#"
pub interface Formatter<T> {
    pub fn format(self, item: T) -> String;
}

impl<T> Formatter<T> for Box {
    fn format(self, item: T) -> String {
        let x = 1 + 2 * 3
        let y = (1 + 2) * 3
        let z = a - (b - c)
        let q = (a ?? b) ?? c
        let r = (-x)?
        let s = -(a + b)
        let u = Degree { ...base, id: 1 }
        if (Degree { id: 1, code: "A" }.id == 1) {
            a;
            -b;
            -c
        }
        "${x} ${y} ${z} ${q} ${r} ${s} ${u}"
    }
}

// trailing EOF comment
"#;
        let out = assert_idempotent(src);
        assert!(out.contains("impl<T> Formatter<T> for Box {"));
        assert!(out.contains("fn format(self, item: T) -> String\n"));
        assert!(out.contains("let x = 1 + 2 * 3"));
        assert!(out.contains("let y = (1 + 2) * 3"));
        assert!(out.contains("let z = a - (b - c)"));
        assert!(out.contains("let q = (a ?? b) ?? c"));
        assert!(out.contains("let r = (-x)?"));
        assert!(out.contains("let s = -(a + b)"));
        assert!(out.contains("let u = Degree { ...base, id: 1 }"));
        assert!(out.contains("        if (Degree { id: 1, code: \"A\" }).id == 1 {"));
        assert!(out.contains("            a\n            (-b)\n            (-c)"));
        assert!(out.ends_with("// trailing EOF comment\n"));
    }

    #[test]
    fn round_trips_remaining_v02_ecosystem_files() {
        for path in [
            "../../examples/v02_ecosystem/badge_pkg/src/badge.rsx",
            "../../examples/v02_ecosystem/slug_leaf/contract.rsx",
        ] {
            let src = std::fs::read_to_string(path).expect("example file should exist");
            assert_idempotent(&src);
        }
    }

    #[test]
    fn formats_interpolated_multiline_strings_and_comments_everywhere() {
        let src = r#"
// top comment
pub struct S {
    // field comment
    pub a: Int, // field trailing
}

pub fn f(col: String) -> String {
    let q = """
        SELECT ${col}
        FROM t
        """
    let list = [
        1, // one
        2,
    ]
    let map = {
        // map entry
        "k": 1,
    }
    q
}
"#;
        let out = assert_idempotent(src);
        assert!(out.contains("// field comment\n    pub a: Int, // field trailing"));
        assert!(out.contains("SELECT ${col}"));
        assert!(out.contains("1, // one"));
        assert!(out.contains("// map entry\n        \"k\": 1,"));
    }

    #[test]
    fn groups_out_of_order_use_declarations_at_top() {
        let src = r#"
pub fn a() -> Int { 1 }
use std/sql::{Sql}
use std/http::{Response, Http}
"#;
        let out = assert_idempotent(src);
        assert!(out.starts_with(
            "use std/sql::{Sql}\nuse std/http::{Http, Response}\n\npub fn a() -> Int {"
        ));
    }

    #[test]
    fn formats_ranges_without_spaces_and_keeps_their_grouping() {
        let messy = r#"
pub fn main() -> Int {
    let n = 4
    let indexes = 0 .. n-1
    let doubled = ( 0..3 ).sort_by_key(fn(i) { i })
    let same = (0..2) == [0, 1]
    let longer = (0..2) + [2]
    let upto = 0..(if same { 1 } else { n })
    for i in  1..n+1 { print("${i}") }
    indexes.len() + doubled.len() + longer.len() + upto.len()
}
"#;
        let out = assert_idempotent(messy);

        assert!(out.contains("let indexes = 0..n - 1\n"), "{out}");
        assert!(
            out.contains("let doubled = (0..3).sort_by_key(fn(i) { i })\n"),
            "{out}"
        );
        assert!(out.contains("let same = (0..2) == [0, 1]\n"), "{out}");
        assert!(out.contains("let longer = (0..2) + [2]\n"), "{out}");
        assert!(out.contains("for i in 1..n + 1 {"), "{out}");
    }

    #[test]
    fn round_trips_repo_example_degrees_rsx() {
        let src = std::fs::read_to_string("../../examples/degrees.rsx")
            .expect("examples/degrees.rsx should exist");
        let out = assert_idempotent(&src);
        assert!(out.contains("// Milestone 1 End-to-End Demo"));
        assert!(out.contains("pub capability Sql {"));
        assert!(out.contains("pub fn DegreeCatalog("));
    }

    #[test]
    fn round_trips_repo_example_degrees_app_rsx() {
        let src = std::fs::read_to_string("../../examples/degrees/app.rsx")
            .expect("examples/degrees/app.rsx should exist");
        let out = assert_idempotent(&src);
        assert!(out.starts_with(
            "use std/sql::{Sql}\nuse std/http::{Error, Method, Request, Response}\nuse std/json\n"
        ));
    }

    #[test]
    fn keeps_module_imports_and_calls_as_written() {
        let src = "use billing\nuse billing/tax::{Bracket, Rate}\nuse labels/render\nuse std/list\n\npub fn gross(net: Int, bracket: Bracket) -> Int {\n    let invoice = billing::first()\n    let scale = tax::scaled\n    net + tax::rate(bracket) + [1, 2].sort_by_key(tax::scaled).sum() + scale(invoice.amount)\n}\n";

        assert_eq!(assert_idempotent(src), src);
    }

    #[test]
    fn keeps_calls_into_standard_modules_as_written() {
        let src = "use std/http::{Request, Response}\nuse std/json\nuse std/crypto\nuse std/list\n\npub fn page(req: Request) -> Response {\n    let raw = json::encode(req.path)\n    let digests = [raw].sort_by_key(crypto::sha256)\n    match json::decode<String>(raw) {\n        Ok(path) => http::json(path, 201),\n        Err(message) => http::bad_request(\"${message} ${digests.len()}\"),\n    }\n}\n";

        assert_eq!(assert_idempotent(src), src);
    }

    #[test]
    fn round_trips_repo_example_v02_ecosystem_main_rsx() {
        let src = std::fs::read_to_string("../../examples/v02_ecosystem/app/src/main.rsx")
            .expect("examples/v02_ecosystem/app/src/main.rsx should exist");
        let out = assert_idempotent(&src);
        assert!(out.contains("use badge_pkg::{AcademicFormatter, Formatter}"));
        assert!(out.contains("    badge_pkg::render_badge(fmt, title, slug)\n"));
        assert!(out.contains("use slug_leaf::{Slug}"));
    }
}

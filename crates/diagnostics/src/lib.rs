//! Span tracking, source map, and human + LLM actionable diagnostics for RustScript (`rsc`).

use std::fmt;

/// Separates the module from the name in the internal name of a function or
/// type that lives in a module: `billing<SEP>total`. Two modules may use one
/// name, so everything behind the parser works on these internal names. The
/// character cannot occur in source code, and no text shown to a person may
/// contain it: see [`display_name`] and [`strip_module_prefixes`].
pub const MODULE_SEPARATOR: char = '\u{1F}';

/// The name behind the parser of what carries the functions of the standard
/// module `json` (`json::encode`, `json::decode<T>`, `json::parse`), which
/// are built into the compiler. Written as `json::name(...)` in source.
pub const JSON_FUNCTIONS: &str = "std/json\u{1F}json";

/// `Patch<T>` of `std/json`, declared in its contract as
/// `enum Patch<T> { Absent, Null, Set(T) }`: a field of a JSON Merge Patch
/// body. The codec, the type checker and the TypeScript emitter know it by
/// this name and these variants.
pub const JSON_PATCH: &str = "Patch";
pub const JSON_PATCH_ABSENT: &str = "Absent";
pub const JSON_PATCH_NULL: &str = "Null";
pub const JSON_PATCH_SET: &str = "Set";

/// Whether the enum `name` with the variants `variant_order` is the
/// `Patch<T>` of `std/json`. A type of a module has a prefixed name, and an
/// enum of a program that only shares the name has other variants.
pub fn is_json_patch(name: &str, variant_order: &[String]) -> bool {
    name == JSON_PATCH && variant_order == [JSON_PATCH_ABSENT, JSON_PATCH_NULL, JSON_PATCH_SET]
}

/// The name behind the parser of what carries the functions of the standard
/// module `std/<qualifier>`: a call `http::json(...)` reaches the standard
/// library through it. A message shows it as `qualifier`.
pub fn std_functions_name(qualifier: &str) -> String {
    format!("std/{qualifier}{MODULE_SEPARATOR}{qualifier}")
}

/// The specifiers a time layout (`"%Y-%m-%d %H:%M"`) knows, as the help of
/// a wrong one lists them.
pub const LAYOUT_HELP: &str = "a layout knows %Y %y %m %d %j %H %I %M %S %p %3f %6f %9f %a %A %b %B %u %V %G %z %:z %Z and %%, such as \"%Y-%m-%d %H:%M\"";

/// What is wrong with a time layout, `None` when nothing is. A layout that
/// text is read with (`reading`) cannot hold the specifiers that only
/// repeat the date or name a zone ambiguously.
pub fn layout_problem(layout: &str, reading: bool) -> Option<String> {
    let mut chars = layout.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            continue;
        }
        let spec = match chars.next() {
            Some(':') => match chars.next() {
                Some('z') => ":z".to_string(),
                Some(other) => format!(":{other}"),
                None => ":".to_string(),
            },
            Some(digit @ ('3' | '6' | '9')) => match chars.next() {
                Some('f') => format!("{digit}f"),
                Some(other) => format!("{digit}{other}"),
                None => digit.to_string(),
            },
            Some(other) => other.to_string(),
            None => {
                return Some(format!(
                    "the layout `{layout}` ends with a lone `%`; write `%%` for a percent sign"
                ));
            }
        };
        match spec.as_str() {
            "%" | "Y" | "y" | "m" | "d" | "H" | "I" | "M" | "S" | "p" | "a" | "A" | "b" | "B"
            | "z" | ":z" | "3f" | "6f" | "9f" => {}
            "Z" if reading => {
                return Some(format!(
                    "`%Z` in the layout `{layout}` cannot be read back: an abbreviation such as `CST` names more than one zone; read the offset with `%z`, or pass the zone"
                ));
            }
            "j" | "u" | "V" | "G" if reading => {
                return Some(format!(
                    "`%{spec}` in the layout `{layout}` cannot be read back; read the date with `%Y`, `%m` and `%d`"
                ));
            }
            "j" | "u" | "V" | "G" | "Z" => {}
            _ => {
                return Some(format!(
                    "`%{spec}` in the layout `{layout}` is not a layout specifier; {LAYOUT_HELP}"
                ));
            }
        }
    }
    None
}

/// Stands where a pass before the type checker took out an expression it
/// has reported. The type checker takes it for a mistake that needs no second
/// message.
pub const REPORTED_EXPR: &str = "\u{1F}reported";

/// The name as it is written in source: `total` for `billing<SEP>total`.
pub fn display_name(name: &str) -> &str {
    match name.rfind(MODULE_SEPARATOR) {
        Some(at) => &name[at + MODULE_SEPARATOR.len_utf8()..],
        None => name,
    }
}

/// `text` with every internal name in it replaced by the name as written.
pub fn strip_module_prefixes(text: String) -> String {
    if !text.contains(MODULE_SEPARATOR) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for piece in text.split_inclusive(MODULE_SEPARATOR) {
        match piece.strip_suffix(MODULE_SEPARATOR) {
            Some(before) => {
                let prefix_len = before
                    .chars()
                    .rev()
                    .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '/'))
                    .count();
                out.push_str(&before[..before.len() - prefix_len]);
            }
            None => out.push_str(piece),
        }
    }
    out
}

/// Compact byte-offset span within a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Span {
    pub file_id: u32,
    pub start: u32,
    pub end: u32,
}

impl Span {
    pub const fn new(file_id: u32, start: u32, end: u32) -> Self {
        Self {
            file_id,
            start,
            end,
        }
    }

    pub fn merge(self, other: Span) -> Span {
        debug_assert_eq!(self.file_id, other.file_id);
        Span {
            file_id: self.file_id,
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEdit {
    pub span: Span,
    pub replacement: String,
}

/// A second place in the source that a diagnostic refers to, with what it
/// is: `first defined` renders as `note: first defined at file:line:col`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Related {
    pub label: String,
    pub span: Span,
}

/// The phase of an error about a spelling the language has only one of
/// (`use x::Name` for `use x::{Name}`, a `;` at the end of a line). The
/// program is still understood, so the later checks run and report with it,
/// and `rsc fmt` reads the file and writes the one spelling.
pub const SPELLING: &str = "spelling";

/// The phase of a warning: advice about a program that is valid. It still
/// compiles and runs, and `rsc fix` applies the fix of a warning like that of
/// an error.
pub const LINT: &str = "lint";

/// Puts the errors about spellings among the others, in the order of the
/// source. One that lies inside the code another error (not a warning) is about
/// is left out:
/// `"42".parse::<Int>()` is told to become `Int.parse("42")`, and the `::`
/// goes with it.
pub fn with_spelling_errors(
    mut errors: Vec<Diagnostic>,
    spelling: Vec<Diagnostic>,
) -> Vec<Diagnostic> {
    if spelling.is_empty() {
        return errors;
    }
    let kept: Vec<Diagnostic> = spelling
        .into_iter()
        .filter(|about_spelling| {
            !errors.iter().filter(|error| error.is_error()).any(|error| {
                error.span.file_id == about_spelling.span.file_id
                    && error.span.start <= about_spelling.span.start
                    && about_spelling.span.end <= error.span.end
            })
        })
        .collect();
    errors.extend(kept);
    errors.sort_by_key(|diagnostic| (diagnostic.span.file_id, diagnostic.span.start));
    errors
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub severity: Severity,
    pub phase: &'static str,
    pub message: String,
    pub span: Span,
    pub expected: Option<String>,
    pub found: Option<String>,
    pub help: Option<String>,
    pub fix: Option<TextEdit>,
    pub related: Option<Related>,
}

impl Diagnostic {
    pub fn error(phase: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            severity: Severity::Error,
            phase,
            message: strip_module_prefixes(message.into()),
            span,
            expected: None,
            found: None,
            help: None,
            fix: None,
            related: None,
        }
    }

    /// A [`Severity::Warning`] of the phase [`LINT`].
    pub fn warning(message: impl Into<String>, span: Span) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(LINT, message, span)
        }
    }

    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    pub fn with_related(mut self, label: impl Into<String>, span: Span) -> Self {
        self.related = Some(Related {
            label: label.into(),
            span,
        });
        self
    }

    pub fn with_fix(mut self, span: Span, replacement: impl Into<String>) -> Self {
        self.fix = Some(TextEdit {
            span,
            replacement: strip_module_prefixes(replacement.into()),
        });
        self
    }

    pub fn with_expected_found(
        mut self,
        expected: impl Into<String>,
        found: impl Into<String>,
    ) -> Self {
        self.expected = Some(strip_module_prefixes(expected.into()));
        self.found = Some(strip_module_prefixes(found.into()));
        self
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(strip_module_prefixes(help.into()));
        self
    }
}

/// The message of a failed `assert`; the place of the call completes it.
pub const ASSERT_FAILED: &str = "assertion failed";

const TEST_SKIPPED: &str = "test skipped: ";

/// The run-time error that ends a test through `skip(reason)`.
pub fn test_skipped(reason: &str) -> String {
    format!("{TEST_SKIPPED}{reason}")
}

/// The reason of an error made by [`test_skipped`].
pub fn skip_reason(err: &str) -> Option<&str> {
    err.strip_prefix(TEST_SKIPPED)
}

const EXIT_REQUESTED: &str = "`Env.exit(";
const EXIT_REQUESTED_END: &str = ")` ended the program; a test mocks `Env` to check the status, and a request cannot end a server";

/// The run-time error that carries `Env.exit(status)` up to the command
/// that ran `main`, which ends the process with `status`.
pub fn exit_requested(status: u8) -> String {
    format!("{EXIT_REQUESTED}{status}{EXIT_REQUESTED_END}")
}

/// The status of an error made by [`exit_requested`].
pub fn exit_status(err: &str) -> Option<u8> {
    err.strip_prefix(EXIT_REQUESTED)?
        .strip_suffix(EXIT_REQUESTED_END)?
        .parse()
        .ok()
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub id: u32,
    pub name: String,
    pub src: String,
    line_starts: Vec<u32>,
}

impl SourceFile {
    pub fn new(id: u32, name: impl Into<String>, src: impl Into<String>) -> Self {
        let src = src.into();
        let mut line_starts = vec![0];
        for (idx, b) in src.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push((idx + 1) as u32);
            }
        }
        Self {
            id,
            name: name.into(),
            src,
            line_starts,
        }
    }

    /// Returns 1-based `(line, column)` in UTF-8 characters.
    pub fn line_col(&self, byte_offset: u32) -> (usize, usize) {
        let clamped = (byte_offset as usize).min(self.src.len());
        let line_idx = match self.line_starts.binary_search(&(clamped as u32)) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let line_start = self.line_starts[line_idx] as usize;
        let slice = &self.src[line_start..clamped];
        let col = slice.chars().count() + 1;
        (line_idx + 1, col)
    }

    pub fn line_text(&self, line_1_based: usize) -> &str {
        let idx = line_1_based.saturating_sub(1);
        let Some(&start) = self.line_starts.get(idx) else {
            return "";
        };
        let end = self
            .line_starts
            .get(idx + 1)
            .map(|&n| (n as usize).saturating_sub(1))
            .unwrap_or(self.src.len());
        let raw = &self.src[start as usize..end];
        raw.strip_suffix('\r').unwrap_or(raw)
    }
}

#[derive(Debug, Default, Clone)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    pub fn new() -> Self {
        Self { files: Vec::new() }
    }

    pub fn add_file(&mut self, name: impl Into<String>, src: impl Into<String>) -> u32 {
        let id = self.files.len() as u32;
        self.files.push(SourceFile::new(id, name, src));
        id
    }

    pub fn get(&self, id: u32) -> Option<&SourceFile> {
        self.files.get(id as usize)
    }

    /// The source text `span` covers.
    pub fn text(&self, span: Span) -> Option<&str> {
        self.get(span.file_id)?
            .src
            .get(span.start as usize..span.end as usize)
    }

    /// The run-time error as the user reads it: a failed `assert` shows the
    /// call as written, which the VM does not have.
    pub fn runtime_message(&self, err: &str, span: Option<Span>) -> String {
        match span.and_then(|span| self.text(span)) {
            Some(call) if err == ASSERT_FAILED => format!("{ASSERT_FAILED}: `{call}`"),
            _ => err.to_string(),
        }
    }

    /// `file:line:col` of the start of `span`.
    pub fn location(&self, span: Span) -> Option<String> {
        let file = self.get(span.file_id)?;
        let (line, col) = file.line_col(span.start);
        Some(format!("{}:{line}:{col}", file.name))
    }

    pub fn render(&self, diag: &Diagnostic) -> String {
        let mut out = String::new();
        let sev = match diag.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let _ = fmt::write(
            &mut out,
            format_args!("{sev}[{}]: {}\n", diag.phase, diag.message),
        );

        if let Some(file) = self.get(diag.span.file_id) {
            let (line, col) = file.line_col(diag.span.start);
            let (end_line, end_col) = file.line_col(diag.span.end);
            let _ = fmt::write(
                &mut out,
                format_args!("  --> {}:{}:{}\n", file.name, line, col),
            );
            let snippet = file.line_text(line);
            let width = line.to_string().len();
            let pad = " ".repeat(width);
            let _ = fmt::write(&mut out, format_args!("  {pad} |\n"));
            let _ = fmt::write(&mut out, format_args!("  {line} | {snippet}\n"));

            let caret_len = if end_line == line && end_col > col {
                end_col - col
            } else {
                1
            };
            let leading = " ".repeat(col.saturating_sub(1));
            let carets = "^".repeat(caret_len);
            let _ = fmt::write(&mut out, format_args!("  {pad} | {leading}{carets}\n"));
        }

        if let (Some(exp), Some(fnd)) = (&diag.expected, &diag.found) {
            let _ = fmt::write(
                &mut out,
                format_args!("  = expected `{exp}`, found `{fnd}`\n"),
            );
        }
        if let Some(related) = &diag.related
            && let Some(file) = self.get(related.span.file_id)
        {
            let (line, col) = file.line_col(related.span.start);
            let _ = fmt::write(
                &mut out,
                format_args!(
                    "  = note: {} at {}:{line}:{col}\n",
                    related.label, file.name
                ),
            );
        }
        if let Some(help) = &diag.help {
            let _ = fmt::write(&mut out, format_args!("  = help: {help}\n"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_status_comes_back_from_its_error() {
        assert_eq!(exit_status(&exit_requested(3)), Some(3));
    }

    #[test]
    fn internal_names_are_shown_as_written() {
        let internal = format!("0/billing/tax{MODULE_SEPARATOR}Rate");
        let diag = Diagnostic::error(
            "typeck",
            format!("expected `List<{internal}>`, found `{internal}`"),
            Span::new(0, 0, 1),
        )
        .with_help(format!("call `{internal}.new()`"));

        assert_eq!(
            (
                display_name(&internal),
                diag.message.as_str(),
                diag.help.as_deref()
            ),
            (
                "Rate",
                "expected `List<Rate>`, found `Rate`",
                Some("call `Rate.new()`")
            )
        );
    }

    #[test]
    fn renders_actionable_diagnostic_with_span_and_help() {
        let mut sm = SourceMap::new();
        let fid = sm.add_file(
            "src/degrees.rsx",
            "pub fn load() -> Int {\n    Sql.query(\"SELECT 1\")\n}\n",
        );
        let diag = Diagnostic::error(
            "capability",
            "function `load` calls `Sql.query`, which requires `!Sql` in its signature",
            Span::new(fid, 27, 36),
        )
        .with_help("change signature to `pub fn load() -> Int !Sql`");

        let rendered = sm.render(&diag);
        assert!(rendered.contains("--> src/degrees.rsx:2:5"));
        assert!(rendered.contains("^^^^^^^^^"));
        assert!(rendered.contains("help: change signature to `pub fn load() -> Int !Sql`"));
    }
}

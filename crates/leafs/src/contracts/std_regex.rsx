pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
    pub cause: Error? = None,
}

// A regular expression that `regex::parse` read. Matching takes time in
// proportion to the length of the text, whatever the pattern: there are
// no back references and no look-around. `\w`, `\d`, `\s`, `\b` and
// `(?i)` know ASCII only, and there are no `\p{...}` classes.
pub struct Regex {
    pub pattern: String,
}

// A part of the text a group of the pattern matched. Positions count
// characters from 0, as `index_of` and `slice` do; `end` is the position
// after the last character.
pub struct Group {
    pub text: String,
    pub start: Int,
    pub end: Int,
}

// Where the pattern matched: the whole match, and each group that took
// part in it by its number (`groups[1]` is the first `(...)`) and, for a
// group written `(?P<name>...)` or `(?<name>...)`, by its name.
pub struct Match {
    pub text: String,
    pub start: Int,
    pub end: Int,
    pub groups: Map<Int, Group> = {},
    pub named: Map<String, Group> = {},
}

// The pattern read once, to match with the other functions. `Invalid`,
// with what is wrong, for a pattern that is not a regular expression or
// uses what the engine does not have (`\p{L}`); a string literal that is
// none is a compile error.
pub fn parse(pattern: String) -> Result<Regex, Error>
// The pattern with every character that has a meaning in a pattern taken
// as it is: `regex::escape("1+1")` is `"1\\+1"`.
pub fn escape(text: String) -> String
// Whether the pattern matches anywhere in `text`.
pub fn is_match(regex: Regex, text: String) -> Bool
// The first match, leftmost first.
pub fn find(regex: Regex, text: String) -> Match?
// The matches that do not overlap, from the left, at most `limit` of them.
pub fn find_all(regex: Regex, text: String, limit: Int = 9223372036854775807) -> List<Match>
    requires limit >= 0 else "`limit` is the most matches to return, zero or more"
// The text with the first `limit` matches replaced by `with`, in which
// `$1` and `${name}` stand for a group and `$$` for a `$`; a group that
// did not take part is empty.
pub fn replace(regex: Regex, text: String, with: String, limit: Int = 9223372036854775807) -> String
    requires limit >= 0 else "`limit` is how many matches to replace, zero or more"
// The pieces of `text` between the matches, at most `limit` of them; the
// last piece holds the rest.
pub fn split(regex: Regex, text: String, limit: Int = 9223372036854775807) -> List<String>
    requires limit >= 1 else "`limit` is the most pieces to return, one or more"

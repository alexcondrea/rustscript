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

// Paths with `/` between their parts, taken apart and put together as
// text: nothing here looks at the disk.

// The parts with `/` between them, cleaned; empty parts are left out.
pub fn join(parts: List<String>) -> String
// The shortest path to the same place: one `/` between parts, no `.`
// parts, a `..` only at the start of a relative path; `"."` for an empty
// one.
pub fn clean(path: String) -> String
// Everything but the last part, cleaned: `"a/b"` for `"a/b/c.txt"`, `"."`
// for a path without a `/`.
pub fn dir(path: String) -> String
// The last part: `"c.txt"` for `"a/b/c.txt"`; `"/"` for `"/"`, `"."` for
// an empty path.
pub fn base(path: String) -> String
// The ending of the last part from its last `.`: `".txt"` for
// `"a/b/c.txt"`, `""` when it has none.
pub fn ext(path: String) -> String
pub fn is_abs(path: String) -> Bool
// The path from `base` to `target`, so that `join([base, it])` is
// `target`; `Invalid` when one is absolute and the other is not, or
// `base` climbs out with `..` further than `target` does.
pub fn relative(base: String, target: String) -> Result<String, Error>
// Whether the whole of `path` matches `pattern`: `*` is any run of
// characters other than `/`, `?` one such character, `[a-z]` and `[^0-9]`
// one character in or not in the set, and `\` takes the next character
// as it is. A `[` without its `]` is a runtime error.
pub fn matches(pattern: String, path: String) -> Bool

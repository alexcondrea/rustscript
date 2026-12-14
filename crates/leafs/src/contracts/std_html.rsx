// Text written for HTML and read back from it. An `<Html>` literal
// escapes the text it interpolates on its own; these are for HTML built or
// read outside one.

// The text with `&`, `<`, `>`, `"` and `'` written as `&amp;`, `&lt;`,
// `&gt;`, `&quot;` and `&#39;`, as an `<Html>` literal writes interpolated
// text: safe between tags and inside a quoted attribute value.
pub fn escape(text: String) -> String
// The text with every character reference replaced by its character:
// the named ones of HTML (`&eacute;`, `&hellip;`) and the numbered ones
// (`&#233;`, `&#x1F600;`), each ended by its `;`. Anything else, such as
// a `&` that starts no reference or `&#0;`, stays as it is.
pub fn unescape(text: String) -> String

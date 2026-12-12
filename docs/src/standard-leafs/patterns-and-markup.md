# Patterns & Markup

Text searched by pattern, and text read and written as markup. Everything here computes and touches nothing outside, so nothing here needs a `mock`.

## `std/regex`

<!-- ignore: the contract of std/regex, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/regex::{Regex, Group, Match, Error}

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
```

- **A pattern is read once.** `regex::parse(pattern)?` gives a `Regex`; the other functions take it and cannot fail. A pattern from a user's input is checked where it comes in: a bad one is an `Invalid` error that says what is wrong (`` pattern `ab(c` is not a regular expression: found open group without closing ')' ``). A pattern written as a string literal, `regex::parse("ab(c")`, is checked when the program is compiled, and a bad one is that error at compile time. A `Regex` written as a struct literal with a bad pattern stops the program at its first use.
- **Time grows with the text, never with the pattern's tries.** The syntax is that of RE2 without its Unicode tables: classes (`\d`, `\w`, `\s`, `[a-z]`, `[[:alpha:]]`), repeats (`*`, `+`, `?`, `{2,4}` and their lazy forms with `?`), anchors (`^`, `$`, `\b`), flags (`(?i)`, `(?m)`, `(?s)`) and groups (`(...)`, `(?:...)`, `(?<name>...)`). There are no back references and no look-around, so no pattern takes exponential time on a hostile text. The engine is built for a small program rather than for speed: matching a large text is slower than in a tuned engine, though still linear.
- **Classes and case are ASCII.** `\d` is `[0-9]`, `\w` is `[0-9A-Za-z_]`, `\s` is `[\t\n\v\f\r ]`, and `\b` is the edge between those word characters and anything else, so `é` is no word character. `(?i)` folds `A`–`Z` only: `(?i)é` does not match `É`. There are no Unicode classes (`\p{L}`, `\pL`, `\P{...}`) and no class intersection, difference or nesting (`[a-z&&b]`, `[a-z--b]`, `[a[b]]`): such a pattern is an `Invalid` error, or a compile error when it is a literal. A pattern for letters beyond ASCII writes them out, as in `[a-zA-Zà-ÿ]`; `.` and `[^β]` still match any character.
- **A backslash in a string literal is written `\\`**: the pattern `\d+` is the literal `"\\d+"`. In a replacement, `$1` is a group by number and `\${name}` by name: `${` starts an interpolation in a string literal, so it is escaped.
- **Positions count characters**, as `index_of` and `slice` do, so `text.slice(found.start, found.end)` is `found.text`.
- **`limit` is the most matches** `find_all` returns and `replace` replaces, and the most pieces `split` returns; without it, all.

```rust
use std/regex::{Error}

fn main() -> Result<(), Error> {
    let date = regex::parse("(?<year>\\d{4})-(\\d{2})-(\\d{2})")?
    let text = "from 2026-12-01 to 2027-01-15"
    for found in regex::find_all(date, text) {
        println("${found.text} at ${found.start}, year ${found.named["year"]}")
    }
    println(regex::replace(date, text, "$3.$2.\${year}"))
    println("${regex::split(regex::parse("\\s*;\\s*")?, "a ; b;c")}")
    Ok(())
}
```

## `std/html`

<!-- ignore: the contract of std/html, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/html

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
```

- **A page is built with `<Html>`**, which escapes on its own; `html::escape` is for HTML that is built as text somewhere else, such as a mail body or a file another tool reads, and gives the same text an `<Html>` literal gives.
- **`html::unescape` reads what a page holds as text**: a title scraped from a page, a field of a feed. Every named reference of HTML is known; one without its `;` is left as it is.
- **A variable named `html` stays a variable**: `html.render()` is the method of a value, `html::escape(text)` the function of the module.

```rust
use std/html

fn main() {
    let note = "Tom & Jerry <3"
    println(html::escape(note))
    println(html::unescape("caf&eacute; &hellip; &#x1F600;"))
}
```

## `std/xml`

<!-- ignore: the contract of std/xml, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/xml::{XmlElement, XmlNode, Error}

// An element of an XML document: its name and its attributes as written
// (`ns:item`, `xmlns:ns`), and what it holds, in order.
pub struct XmlElement {
    pub name: String,
    pub attributes: Map<String, String> = {},
    pub children: List<XmlNode> = [],
}

// What an element holds: an element, or text with its references
// replaced (a CDATA section is text too).
pub enum XmlNode {
    Element(XmlElement),
    Text(String),
}

// The root element of a document, with every element, attribute and text
// as written; comments, processing instructions and the `<?xml ...?>`
// line are left out. `Invalid`, with the line, for text that is not well
// formed, for a `<!DOCTYPE ...>` (its entities could read files or grow
// without end) and for elements nested more than 512 deep.
pub fn parse(text: String) -> Result<XmlElement, Error>
// The element as XML text, `&`, `<`, `>` and `"` escaped; an element
// without children is written `<name/>`.
pub fn build(root: XmlElement) -> String
// The root element read into `T`: a field is the attribute of its name,
// or else the child element of its name (every such child for a `List`,
// none an empty list unless the field has a default; any other missing
// field is its default or `None`); a field named `text`
// that is neither is the text of the element. Numbers, `Bool`, `Decimal`,
// dates and enums without data are read from text. `Invalid`, naming the
// field, when the text does not fit `T`.
pub fn decode<T>(text: String) -> Result<T, Error>
// The value as the element `root`: each field a child element of its
// name, the elements of a `List` one after the other, `None` left out, a
// field named `text` the text of the element.
pub fn encode<T>(value: T, root: String) -> String
```

- **Two ways in, for two kinds of document.** A document whose shape the program knows is read with `xml::decode<T>`, as JSON is with `json::decode<T>`; any other document, or one whose order of text and elements matters (`<p>a <b>b</b> c</p>`), is read with `xml::parse` into `XmlElement` and `XmlNode`, the same way `json::parse` gives a `Json`.
- **Attributes and child elements are read alike.** A field `id` is the attribute `id="7"`, or else the child `<id>7</id>`; a `List` field is every child of its name, an empty list when there is none (XML has no other way to write one) unless the field declares a default; any other missing field is its default or `None`. A field named `text` holds the element's own text, so `<total currency="EUR">12.50</total>` is `Price { currency: String, text: Decimal }`.
- **`xml::encode` writes every field as a child element**, a `List` as one element per item (`item` for a list at the top), the `text` field as the element's text. A format that wants attributes, such as a feed or an SVG, is written with `xml::build`, which writes the tree exactly.
- **What reading refuses**: a `<!DOCTYPE ...>` (a document type's entities can read local files or expand without end), a reference other than `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` and the numbered ones, and elements nested more than 512 deep. Each is an `Invalid` error with the line.
- **Names stay as written**: `<atom:link>` is the element `atom:link`, and `xmlns:atom` is an attribute; namespaces are not resolved.
- **`xml::parse` keeps every text**, the line breaks and spaces between elements too, so `xml::build(xml::parse(raw)?)` writes the document back without its comments and its `<?xml ...?>` line. A document that needs that line starts with it: `"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n${xml::build(root)}"`.

```rust
use std/xml::{XmlElement, XmlNode, Error}

pub struct Item {
    pub id: Int,
    pub title: String,
}

pub struct Feed {
    pub item: List<Item> = [],
}

fn main() -> Result<(), Error> {
    let feed = xml::decode<Feed>("<feed><item id=\"1\"><title>First</title></item></feed>")?
    println("${feed.item[0]}")
    let link = XmlElement { name: "a", attributes: { "href": "/items/1" }, children: [XmlNode::Text("First")] }
    println(xml::build(link))
    Ok(())
}
```

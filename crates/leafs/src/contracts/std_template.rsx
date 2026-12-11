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

// A template that `template::parse` read: text with `{{name}}`
// placeholders, read when the program runs (from a file, a database, a
// request), not written into the program as an `<Html>` literal is.
pub struct Template {
    pub source: String,
}

// The text read as a template. `{{name}}` and `{{a.b}}` write a value of
// the data, `{{.}}` the value in scope; `{{#name}}...{{/name}}` writes
// its part once for every element of a `List`, with the element in scope,
// once for `true`, and once for a present optional with its value in scope;
// `{{^name}}...{{/name}}` writes its part for `false`, `None` and an empty
// `List`; `{{! comment }}` writes nothing. A section tag or a comment
// alone on its line takes the line with it. `Invalid`, with the line and
// the column, for a section not closed, closed by another name or closed
// without being opened, for sections nested more than 512 deep, for a
// tag not closed, and for `{{{name}}}`, `{{&name}}`, `{{>partial}}` and
// `{{=<% %>=}}`, which this module does not have.
pub fn parse(text: String) -> Result<Template, Error>
// The template written with the values of `data`, a struct or a `Map`
// with `String` keys, as they are. A name is looked up in the value in
// scope, then in the ones around it, out to `data`. `Invalid`, naming it,
// for a name that none of them has, for a placeholder whose value is a
// struct, a `Map` or a `List`, and for a section over anything other than
// a `List`, a `Bool` or an optional. A `None` writes nothing.
pub fn render_text<T>(template: Template, data: T) -> Result<String, Error>
// The template written as HTML, each value escaped for where it stands:
// between tags and inside a quoted attribute value as an `<Html>` literal
// escapes `${value}`, and at the start of a URL attribute (`href`, `src`,
// ...) with a scheme other than `http`, `https`, `mailto` and `tel`
// written as `#`. An `Html` value between tags is written as it is. The
// text of the template is written as it is. `Invalid`, besides what
// `render_text` refuses, for a placeholder inside `<script>`, `<style>`
// or a comment, in an `on...` or `style` attribute, in an attribute
// without quotes or elsewhere inside a tag, and in the scheme of a URL;
// and for a section that ends somewhere else in the HTML than it starts.
pub fn render_html<T>(template: Template, data: T) -> Result<Html, Error>

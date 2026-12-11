# Templates (`std/template`)

An `<Html>` literal is a view written into the program. A template is text the program reads when it runs, from a file, a database or a request, and fills in with a value: a mail body an editor changes, a page theme, a notice a customer words.

## `std/template`

<!-- ignore: the contract of std/template, which the compiler already defines, so a copy is defined twice -->
```rust,ignore
use std/template::{Template, Error}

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
```

- **Logic-less.** A template names values and repeats or skips parts; it has no conditions, calls or arithmetic. What a page needs computed is computed in the program and passed in the data, as a field.
- **Parse once, render many times.** `template::parse` finds every broken section and tag with its line and column; render with the `Template` as often as needed.
- **A missing name is an error**, not an empty text: `{{custmer}}` is `Invalid` and names `custmer`. A field that is `None` is there, and writes nothing; `{{^email}}...{{/email}}` writes a part for it.
- **Names are looked up outward.** Inside `{{#items}}`, `{{name}}` is the element's field, and `{{shop}}` the field of the data around it when the element has none.
- **`render_text` writes values as they are**, for a mail body, a config file or a message. Values are written as `${value}` writes them: numbers, `Decimal`, dates, `Bool`, an enum without data.
- **`render_html` escapes by place.** Between tags and inside a quoted attribute value (`"..."` or `'...'`) a value is escaped exactly as an `<Html>` literal escapes it; at the start of `href`, `src` and the other URL attributes, a `javascript:` or `data:` URL becomes `#`, as in a literal. The places no escaping makes safe, a `<script>` or `<style>`, an `onclick` or `style` attribute, an attribute without quotes, a tag name, a comment and the scheme of a URL, are `Invalid` when the template is rendered, whatever the data.
- **A section stays where it starts** in the HTML: one that opens a tag, a quote or a comment it does not close is `Invalid`, so every repetition is escaped the same way.
- **Markup is passed as `Html`.** There is no `{{{raw}}}`: a value that is markup is an `Html` value, built with a literal or another template, and written as it is between tags. The `Html` that `render_html` returns goes into a literal (`<main>${body}</main>`) or into `http::html` unchanged.

```rust
use std/template::{Template, Error}

pub struct Item {
    pub name: String,
    pub price: Decimal,
}

pub struct Order {
    pub customer: String,
    pub items: List<Item>,
    pub note: String?,
}

fn main() -> Result<(), Error> {
    let order = Order { customer: "Ada & Co", items: [Item { name: "tea", price: 1.50d }], note: None }
    let mail = template::parse("Dear {{customer}},\n{{#items}}\n- {{name}}: {{price}}\n{{/items}}\n{{^note}}No note.{{/note}}\n")?
    println(template::render_text(mail, order)?)
    let page = template::parse("<h1>{{customer}}</h1><ul>{{#items}}<li>{{name}}</li>{{/items}}</ul>")?
    let body = template::render_html(page, order)?
    println(<main>${body}</main>.render())
    Ok(())
}
```

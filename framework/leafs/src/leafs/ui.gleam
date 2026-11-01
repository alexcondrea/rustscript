// framework/leafs/src/leafs/ui.gleam
// Platform Leaf: Pure Gleam typed HTML combinators, HTMX attributes, and generic shell layout.

import gleam/list
import gleam/string

pub type Attribute {
  Attribute(name: String, value: String)
}

pub type Html {
  Element(tag: String, attrs: List(Attribute), children: List(Html))
  TextNode(content: String)
  RawHtml(content: String)
}

// Elements
pub fn div(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("div", attrs, children)
}

pub fn span(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("span", attrs, children)
}

pub fn section(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("section", attrs, children)
}

pub fn header(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("header", attrs, children)
}

pub fn footer(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("footer", attrs, children)
}

pub fn nav(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("nav", attrs, children)
}

pub fn main_el(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("main", attrs, children)
}

pub fn h1(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("h1", attrs, children)
}

pub fn h2(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("h2", attrs, children)
}

pub fn h3(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("h3", attrs, children)
}

pub fn p(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("p", attrs, children)
}

pub fn pre(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("pre", attrs, children)
}

pub fn code(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("code", attrs, children)
}

pub fn a(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("a", attrs, children)
}

pub fn button(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("button", attrs, children)
}

pub fn form(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("form", attrs, children)
}

pub fn input(attrs: List(Attribute)) -> Html {
  Element("input", attrs, [])
}

pub fn textarea(attrs: List(Attribute), content: String) -> Html {
  Element("textarea", attrs, [TextNode(content)])
}

pub fn select(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("select", attrs, children)
}

pub fn option(attrs: List(Attribute), label_str: String) -> Html {
  Element("option", attrs, [TextNode(label_str)])
}

pub fn label(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("label", attrs, children)
}

pub fn ul(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("ul", attrs, children)
}

pub fn li(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("li", attrs, children)
}

pub fn table(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("table", attrs, children)
}

pub fn thead(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("thead", attrs, children)
}

pub fn tbody(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("tbody", attrs, children)
}

pub fn tr(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("tr", attrs, children)
}

pub fn th(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("th", attrs, children)
}

pub fn td(attrs: List(Attribute), children: List(Html)) -> Html {
  Element("td", attrs, children)
}

pub fn text(content: String) -> Html {
  TextNode(content)
}

pub fn raw(content: String) -> Html {
  RawHtml(content)
}

// Attributes
pub fn class(classes: String) -> Attribute {
  Attribute("class", classes)
}

pub fn id(id_str: String) -> Attribute {
  Attribute("id", id_str)
}

pub fn href(url: String) -> Attribute {
  Attribute("href", url)
}

pub fn action(url: String) -> Attribute {
  Attribute("action", url)
}

pub fn method(m: String) -> Attribute {
  Attribute("method", m)
}

pub fn attr_type(val: String) -> Attribute {
  Attribute("type", val)
}

pub fn name(val: String) -> Attribute {
  Attribute("name", val)
}

pub fn value(val: String) -> Attribute {
  Attribute("value", val)
}

pub fn placeholder(val: String) -> Attribute {
  Attribute("placeholder", val)
}

pub fn attr(name: String, val: String) -> Attribute {
  Attribute(name, val)
}

// HTMX Attributes
pub fn hx_get(url: String) -> Attribute {
  Attribute("hx-get", url)
}

pub fn hx_post(url: String) -> Attribute {
  Attribute("hx-post", url)
}

pub fn hx_patch(url: String) -> Attribute {
  Attribute("hx-patch", url)
}

pub fn hx_delete(url: String) -> Attribute {
  Attribute("hx-delete", url)
}

pub fn hx_target(selector: String) -> Attribute {
  Attribute("hx-target", selector)
}

pub fn hx_swap(strategy: String) -> Attribute {
  Attribute("hx-swap", strategy)
}

// Renderer
pub fn render(node: Html) -> String {
  case node {
    TextNode(str) -> escape_html(str)
    RawHtml(str) -> str
    Element(tag, attrs, children) -> {
      let rendered_attrs = case attrs {
        [] -> ""
        _ ->
          " "
          <> {
            attrs
            |> list.map(fn(a) {
              a.name <> "=\"" <> escape_html(a.value) <> "\""
            })
            |> string.join(" ")
          }
      }
      let rendered_children =
        children
        |> list.map(render)
        |> string.join("")

      case tag {
        "input" -> "<" <> tag <> rendered_attrs <> " />"
        _ ->
          "<"
          <> tag
          <> rendered_attrs
          <> ">"
          <> rendered_children
          <> "</"
          <> tag
          <> ">"
      }
    }
  }
}

pub fn page_shell(
  title_str: String,
  brand: String,
  nav_links: List(#(String, String)),
  active_nav: String,
  content: Html,
) -> Html {
  let nav_html =
    nav_links
    |> list.map(fn(item) {
      let #(label_text, path) = item
      "<a href=\""
      <> escape_html(path)
      <> "\" class=\""
      <> nav_class(path, active_nav)
      <> "\">"
      <> escape_html(label_text)
      <> "</a>"
    })
    |> string.join("\n        ")

  raw(
    "<!DOCTYPE html>\n"
    <> "<html lang=\"en\" class=\"h-full bg-slate-50 text-slate-900\">\n"
    <> "<head>\n"
    <> "  <meta charset=\"UTF-8\">\n"
    <> "  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n"
    <> "  <title>"
    <> escape_html(title_str)
    <> " - "
    <> escape_html(brand)
    <> "</title>\n"
    <> "  <script src=\"https://cdn.tailwindcss.com\"></script>\n"
    <> "  <script src=\"https://unpkg.com/htmx.org@1.9.12\"></script>\n"
    <> "</head>\n"
    <> "<body class=\"min-h-full flex flex-col font-sans\">\n"
    <> "  <header class=\"border-b border-slate-200 bg-white sticky top-0 z-10\">\n"
    <> "    <div class=\"max-w-5xl mx-auto px-4 h-14 flex items-center justify-between\">\n"
    <> "      <a href=\"/\" class=\"font-black text-lg text-indigo-600 tracking-tight\">"
    <> escape_html(brand)
    <> "</a>\n"
    <> "      <nav class=\"flex gap-4 text-sm font-medium text-slate-600\">\n"
    <> "        "
    <> nav_html
    <> "\n"
    <> "      </nav>\n"
    <> "    </div>\n"
    <> "  </header>\n"
    <> "  <main class=\"max-w-5xl mx-auto px-4 py-8 flex-1 w-full\">\n"
    <> render(content)
    <> "\n"
    <> "  </main>\n"
    <> "</body>\n"
    <> "</html>",
  )
}

fn nav_class(path: String, active: String) -> String {
  case path == active {
    True -> "text-indigo-600 font-semibold"
    False -> "hover:text-slate-900"
  }
}

fn escape_html(str: String) -> String {
  str
  |> string.replace("&", "&amp;")
  |> string.replace("<", "&lt;")
  |> string.replace(">", "&gt;")
  |> string.replace("\"", "&quot;")
}

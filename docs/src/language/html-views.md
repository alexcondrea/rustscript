# XSS-Safe `<Html>` Views

RustScript includes native `<Html>` expressions as a first-class typed value (`Html`)—no external template engine and no string-concatenation XSS bugs.

## Core Rules

1. **Auto-escaping:** Interpolated `String` expressions (`${user.name}`) are automatically HTML-escaped.
2. **Typed splicing:** Interpolated `Html` and `List<Html>` values are spliced directly as markup.
3. **Static text must be quoted:** Inside tags, static text is written as `"..."` (or `${expr}`), keeping the grammar unambiguous for both parsers and LLMs.
4. **Attributes:** Static attributes use `class="btn"`, dynamic attributes use `href=${url}`, and boolean attributes work natively (`<input disabled />`).
5. **Tag start:** `<` begins an element only when the tag name follows directly (`<p>`, not `< p>`).
6. **Event handlers:** an attribute whose name starts with `on` (`onclick`, `onmouseover`) takes a fixed text only. An interpolated value in one (`onclick=${url}`, `onclick="go('${id}')"`) is a compile error: `an event handler attribute takes no interpolated value`, help: set the handler in a script file and pass data through a `data-` attribute (`data-id=${id}`).
7. **URL attributes:** in `href`, `src`, `action`, `formaction`, `poster`, `cite`, `srcset` (its first URL) and `xlink:href`, an interpolated value is kept when it is relative (`/page`, `#top`, `?page=2`, `page.html`) or has the scheme `http`, `https`, `mailto` or `tel`. Any other scheme (`javascript:`, `data:`, ...) is rendered as `#`. The scheme is read the way a browser reads it: case does not matter, and spaces and control characters around or inside it are dropped (`  JaVaScRiPt:` is caught). A fixed text in the markup (`href="tel:+49"`) is written as it is.
8. **Rendering:** `page.render()` returns the markup as a `String`, e.g. to check a view in a test: `assert(page.render().contains("6 credits"))`. `Html` has no other methods.

## Example Component

```rust
pub struct Item {
    pub sku: String,
    pub name: String,
    pub qty: Int,
}

pub fn CartPage(title: String, items: List<Item>) -> Html {
    <main class="container">
        <h1>${title}</h1>
        <p>"Items currently in your cart:"</p>
        <ul>
            ${for item in items {
                <li data-sku=${item.sku}>
                    <strong>${item.name}</strong>
                    <span>" (${item.qty}x)"</span>
                </li>
            }}
        </ul>
    </main>
}
```

## Returning `<Html>` from HTTP Routes

Pass any `Html` value to `http::html(...)` (which sets `Content-Type: text/html; charset=utf-8`):

```rust
use std/http::{Http, Request, Response, Error}

# pub struct Item { pub sku: String, pub name: String, pub qty: Int }
# pub fn CartPage(title: String, items: List<Item>) -> Html { <main>${title}</main> }
pub fn main() -> Result<(), Error> !Http {
    Http.serve(routes)
}

pub fn routes(req: Request) -> Result<Response, Error> {
    if req.accepts_html() {
        Ok(http::html(CartPage("Your Cart", [])))
    } else {
        Ok(http::json([]))
    }
}
```

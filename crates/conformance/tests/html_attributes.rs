//! A value of the program in an attribute cannot run code: an event handler
//! takes no interpolated value, and a URL attribute with a scheme other than
//! `http`, `https`, `mailto` or `tel` is rendered as `#`.

use rsc_conformance::{check_source, run_source};

fn errors(source: &str) -> Vec<(String, String)> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

fn page(element: &str) -> String {
    format!(
        "pub fn Link(url: String) -> Html {{\n    {element}\n}}\n\npub fn main() {{\n    println(\"${{Link(\"x\")}}\")\n}}\n"
    )
}

fn rendered(attribute: &str, url: &str) -> String {
    let source = format!(
        "pub fn Link(url: String) -> Html {{\n    <a {attribute}>\"x\"</a>\n}}\n\npub fn main() {{\n    println(\"${{Link({url:?})}}\")\n}}\n"
    );
    run_source(&source).unwrap()
}

const HANDLER_ERROR: &str = "an event handler attribute takes no interpolated value";
const HANDLER_HELP: &str =
    "set the handler in a script file and pass data through a `data-` attribute";

#[test]
fn event_handler_with_an_interpolated_value_is_an_error() {
    assert_eq!(
        errors(&page("<a href=${url} onclick=${url}>\"x\"</a>")),
        [(HANDLER_ERROR.to_string(), HANDLER_HELP.to_string())]
    );
}

#[test]
fn event_handler_with_text_around_an_interpolation_is_an_error() {
    assert_eq!(
        errors(&page("<a onmouseover=\"go('${url}')\">\"x\"</a>")),
        [(HANDLER_ERROR.to_string(), HANDLER_HELP.to_string())]
    );
}

#[test]
fn event_handler_name_in_capitals_is_an_error() {
    assert_eq!(errors(&page("<a ONCLICK=${url}>\"x\"</a>")).len(), 1);
}

#[test]
fn event_handler_with_a_fixed_text_is_fine() {
    assert_eq!(errors(&page("<a onclick=\"close()\">\"x\"</a>")), []);
}

#[test]
fn data_attribute_with_an_interpolated_value_is_fine() {
    assert_eq!(errors(&page("<a data-url=${url}>\"x\"</a>")), []);
}

#[test]
fn javascript_url_in_href_is_rendered_as_a_hash() {
    assert_eq!(
        rendered("href=${url}", "javascript:alert(1)"),
        "<a href=\"#\">x</a>"
    );
}

#[test]
fn scheme_in_capitals_with_spaces_in_front_is_rendered_as_a_hash() {
    assert_eq!(
        rendered("href=${url}", "  JaVaScRiPt:alert(1)"),
        "<a href=\"#\">x</a>"
    );
}

#[test]
fn control_characters_inside_the_scheme_are_dropped_before_it_is_read() {
    assert_eq!(
        rendered("href=${url}", "java\tscript:alert(1)"),
        "<a href=\"#\">x</a>"
    );
}

#[test]
fn data_url_in_src_is_rendered_as_a_hash() {
    let source = "pub fn Image(url: String) -> Html {\n    <img src=${url} />\n}\n\npub fn main() {\n    println(\"${Image(\"data:text/html,x\")}\")\n}\n";

    assert_eq!(run_source(source).unwrap(), "<img src=\"#\" />");
}

#[test]
fn url_with_an_interpolation_inside_a_text_is_checked_as_a_whole() {
    assert_eq!(
        rendered("href=\"${url}x\"", "javascript:"),
        "<a href=\"#\">x</a>"
    );
}

#[test]
fn allowed_and_relative_urls_stay_as_they_are() {
    let urls = [
        "https://example.com/a?b=1",
        "http://example.com",
        "mailto:a@example.com",
        "tel:+4912345",
        "/path/x",
        "#top",
        "?page=2",
        "page.html",
        "HTTPS://EXAMPLE.COM",
    ];
    let all_kept = urls
        .iter()
        .all(|url| rendered("href=${url}", url).contains(&format!("href=\"{url}\"")));

    assert!(all_kept);
}

#[test]
fn fixed_url_in_the_markup_is_not_changed() {
    assert_eq!(
        rendered("href=\"tel:+49\"", "unused"),
        "<a href=\"tel:+49\">x</a>"
    );
}

#[test]
fn first_url_of_a_srcset_decides() {
    let source = "pub fn Image(url: String) -> Html {\n    <img srcset=${url} />\n}\n\npub fn main() {\n    println(\"${Image(\"javascript:x 1x, a.png 2x\")}\")\n}\n";

    assert_eq!(run_source(source).unwrap(), "<img srcset=\"#\" />");
}

#[test]
fn other_attributes_keep_a_value_with_a_colon() {
    assert_eq!(
        rendered("title=${url}", "javascript:alert(1)"),
        "<a title=\"javascript:alert(1)\">x</a>"
    );
}

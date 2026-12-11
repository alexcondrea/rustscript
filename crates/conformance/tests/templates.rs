//! `std/template`: templates read when the program runs, written as text or
//! as HTML escaped for where each value stands; unsafe places, missing
//! names and broken sections are `Invalid`.

use rsc_conformance::run_source;

const TYPES: &str = r#"
pub enum Status { Open, Paid }
pub struct Item { pub name: String, pub price: Decimal }
pub struct Customer { pub name: String, pub email: String? }
pub struct Order {
    pub customer: Customer,
    pub items: List<Item>,
    pub paid: Bool,
    pub note: String?,
    pub status: Status,
    pub link: String,
}
pub struct Flags { pub yes: Bool, pub no: Bool, pub some: String?, pub none: String?, pub empty: List<String> }

fn order() -> Order {
    Order {
        customer: Customer { name: "Ada <&> \"'", email: None },
        items: [Item { name: "tea", price: 1.50d }, Item { name: "cake", price: 2.00d }],
        paid: true,
        note: None,
        status: Status::Paid,
        link: "javascript:alert(1)",
    }
}

fn text(source: String) -> Result<String, Error> {
    template::render_text(template::parse(source)?, order())
}

fn html(source: String) -> Result<String, Error> {
    Ok(template::render_html(template::parse(source)?, order())?.render())
}
"#;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/template::{{Template, Error}}\nuse std/text\n{TYPES}\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

fn text_of(source: &str) -> String {
    printed(&format!("    println(text({source:?})?)"))
}

fn html_of(source: &str) -> String {
    printed(&format!("    println(html({source:?})?)"))
}

#[test]
fn render_text_writes_names_dotted_names_and_values_as_they_are() {
    assert_eq!(
        text_of("{{customer.name}} owes for {{status}}"),
        "Ada <&> \"' owes for Status::Paid"
    );
}

#[test]
fn a_section_over_a_list_writes_its_part_for_every_element() {
    assert_eq!(
        text_of("{{#items}}{{name}}={{price}};{{/items}}"),
        "tea=1.50;cake=2.00;"
    );
}

#[test]
fn a_name_not_in_the_element_is_looked_up_in_the_scopes_around_it() {
    assert_eq!(
        text_of("{{#items}}{{customer.email}}{{name}}/{{paid}};{{/items}}"),
        "tea/true;cake/true;"
    );
}

#[test]
fn dot_is_the_element_in_scope() {
    let output = printed(
        r#"    let t = template::parse("{{#tags}}<{{.}}>{{/tags}}")?
    println(template::render_text(t, {"tags": ["a", "b"]})?)"#,
    );

    assert_eq!(output, "<a><b>");
}

#[test]
fn a_section_writes_once_for_true_and_a_present_optional_never_for_false_none_or_empty() {
    let output = printed(
        r#"    let t = template::parse("{{#yes}}Y{{/yes}}{{#no}}N{{/no}}{{#some}}[{{.}}]{{/some}}{{#none}}none{{/none}}{{#empty}}E{{/empty}}")?
    let data = Flags { yes: true, no: false, some: Some("s"), none: None, empty: [] }
    println(template::render_text(t, data)?)"#,
    );

    assert_eq!(output, "Y[s]");
}

#[test]
fn an_inverted_section_writes_for_false_none_and_an_empty_list_only() {
    let output = printed(
        r#"    let t = template::parse("{{^yes}}Y{{/yes}}{{^no}}N{{/no}}{{^some}}S{{/some}}{{^none}}O{{/none}}{{^empty}}E{{/empty}}")?
    let data = Flags { yes: true, no: false, some: Some("s"), none: None, empty: [] }
    println(template::render_text(t, data)?)"#,
    );

    assert_eq!(output, "NOE");
}

#[test]
fn comments_write_nothing_and_a_section_tag_alone_on_its_line_takes_the_line() {
    assert_eq!(
        text_of("Items:\n  {{! one per line }}\n  {{#items}}\n- {{name}}\n  {{/items}}\nend"),
        "Items:\n- tea\n- cake\nend"
    );
}

#[test]
fn a_none_value_writes_nothing() {
    assert_eq!(text_of("[{{note}}]"), "[]");
}

#[test]
fn a_map_with_string_keys_is_data_too() {
    let output = printed(
        r#"    let t = template::parse("{{greeting}}, {{who}}")?
    println(template::render_text(t, {"greeting": "Hello", "who": "Ada"})?)"#,
    );

    assert_eq!(output, "Hello, Ada");
}

#[test]
fn a_missing_name_is_invalid_and_named() {
    assert_eq!(
        text_of("Dear {{customer.title}}"),
        "error: line 1, column 6: `customer` has no value named `title` for `{{customer.title}}` ErrorKind::Invalid"
    );
}

#[test]
fn a_name_missing_from_every_scope_is_invalid() {
    assert_eq!(
        text_of("{{#items}}{{sku}}{{/items}}"),
        "error: line 1, column 11: the data has no value named `sku` for `{{sku}}` ErrorKind::Invalid"
    );
}

#[test]
fn a_placeholder_naming_a_list_is_invalid() {
    assert_eq!(
        text_of("{{items}}"),
        "error: line 1, column 1: `items` is a `List`; write its elements with `{{#items}}{{.}}{{/items}}` ErrorKind::Invalid"
    );
}

#[test]
fn a_section_over_a_string_is_invalid() {
    assert_eq!(
        text_of("{{#link}}x{{/link}}"),
        "error: line 1, column 1: `link` is a `String`; a section goes over a `List`, a `Bool` or an optional ErrorKind::Invalid"
    );
}

#[test]
fn an_unclosed_section_is_invalid_with_its_line_and_column() {
    assert_eq!(
        printed(r#"    let _ = template::parse("a\n  {{#items}}x")?"#),
        "error: line 2, column 3: `{{#items}}` is not closed; close it with `{{/items}}` ErrorKind::Invalid"
    );
}

#[test]
fn a_section_closed_by_another_name_is_invalid() {
    assert_eq!(
        printed(r#"    let _ = template::parse("{{#items}}x\n{{/paid}}")?"#),
        "error: line 2, column 1: `{{/paid}}` closes `{{#items}}`, opened at line 1, column 1; close it with `{{/items}}` ErrorKind::Invalid"
    );
}

#[test]
fn a_close_without_an_open_section_is_invalid() {
    assert_eq!(
        printed(r#"    let _ = template::parse("x {{/paid}}")?"#),
        "error: line 1, column 3: `{{/paid}}` closes a section that was not opened ErrorKind::Invalid"
    );
}

#[test]
fn a_tag_not_closed_is_invalid() {
    assert_eq!(
        printed(r#"    let _ = template::parse("Hi {{name")?"#),
        "error: line 1, column 4: `{{` is not closed with `}}` ErrorKind::Invalid"
    );
}

#[test]
fn raw_output_partials_and_delimiter_changes_are_invalid() {
    let output = printed(
        r#"    for source in ["{{{name}}}", "{{&name}}", "{{>footer}}", "{{=<% %>=}}", "{{a b}}"] {
        match template::parse(source) {
            Ok(_) => println("parsed ${source}"),
            Err(e) => println("${e.kind}"),
        }
    }"#,
    );

    assert_eq!(output, "ErrorKind::Invalid\n".repeat(5).trim_end());
}

#[test]
fn render_html_escapes_text_and_attributes_byte_for_byte_like_an_html_literal() {
    let output = printed(
        r#"    let name = order().customer.name
    let literal = <p title=${name}>${name}</p>
    println("${html("<p title=\"{{customer.name}}\">{{customer.name}}</p>")? == literal.render()}")"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn render_html_writes_the_template_text_as_it_is() {
    assert_eq!(
        html_of(
            "<!DOCTYPE html>\n<ul class='list'>{{#items}}<li data-price=\"{{price}}\">{{name}}</li>{{/items}}</ul><br>"
        ),
        "<!DOCTYPE html>\n<ul class='list'><li data-price=\"1.50\">tea</li><li data-price=\"2.00\">cake</li></ul><br>"
    );
}

#[test]
fn a_single_quoted_attribute_value_is_escaped() {
    assert_eq!(
        html_of("<a title='{{customer.name}}'>x</a>"),
        "<a title='Ada &lt;&amp;&gt; &quot;&#39;'>x</a>"
    );
}

#[test]
fn a_javascript_url_at_the_start_of_href_is_written_as_a_hash_like_an_html_literal() {
    let output = printed(
        r#"    let link = order().link
    println(html("<a href=\"{{link}}\">x</a>")?)
    println(<a href=${link}>"x"</a>.render())"#,
    );

    assert_eq!(output, "<a href=\"#\">x</a>\n<a href=\"#\">x</a>");
}

#[test]
fn a_value_after_the_path_of_a_url_is_only_escaped() {
    assert_eq!(
        html_of("<img src=\"/items/{{customer.name}}.png\">"),
        "<img src=\"/items/Ada &lt;&amp;&gt; &quot;&#39;.png\">"
    );
}

#[test]
fn an_html_value_between_tags_is_written_as_it_is() {
    let output = printed(
        r#"    let t = template::parse("<div>{{body}}</div><p title=\"{{body}}\"></p>")?
    println(template::render_html(t, {"body": <b>"bold"</b>})?.render())"#,
    );

    assert_eq!(
        output,
        "<div><b>bold</b></div><p title=\"&lt;b&gt;bold&lt;/b&gt;\"></p>"
    );
}

#[test]
fn rendered_html_goes_into_an_html_literal_unescaped() {
    let output = printed(
        r#"    let part = template::render_html(template::parse("<i>{{status}}</i>")?, order())?
    println(<section>${part}</section>.render())"#,
    );

    assert_eq!(output, "<section><i>Status::Paid</i></section>");
}

#[test]
fn a_placeholder_inside_script_is_invalid() {
    assert_eq!(
        html_of("<script>var name = \"{{customer.name}}\";</script>"),
        "error: line 1, column 21: `{{customer.name}}` stands inside `<script>`, where escaping cannot make it safe ErrorKind::Invalid"
    );
}

#[test]
fn a_placeholder_inside_style_is_invalid() {
    assert_eq!(
        html_of("<STYLE>p { color: {{link}} }</STYLE>"),
        "error: line 1, column 19: `{{link}}` stands inside `<style>`, where escaping cannot make it safe ErrorKind::Invalid"
    );
}

#[test]
fn a_placeholder_after_a_closed_script_is_text_again() {
    assert_eq!(
        html_of("<script>go()</script ><p>{{status}}</p>"),
        "<script>go()</script ><p>Status::Paid</p>"
    );
}

#[test]
fn a_placeholder_in_an_event_or_style_attribute_is_invalid() {
    let output = printed(
        r#"    for source in ["<b onclick=\"{{link}}\">", "<b OnMouseOver='{{link}}'>", "<b style=\"color: {{link}}\">"] {
        match html(source) {
            Ok(markup) => println(markup),
            Err(e) => println(e.message),
        }
    }"#,
    );

    assert_eq!(
        output,
        "line 1, column 13: `{{link}}` stands in an `on...` or `style` attribute, where escaping cannot make it safe\nline 1, column 17: `{{link}}` stands in an `on...` or `style` attribute, where escaping cannot make it safe\nline 1, column 18: `{{link}}` stands in an `on...` or `style` attribute, where escaping cannot make it safe"
    );
}

#[test]
fn a_placeholder_in_an_unquoted_attribute_is_invalid() {
    assert_eq!(
        html_of("<b title={{link}}>"),
        "error: line 1, column 10: `{{link}}` stands in an attribute value without quotes; put the value in `\"...\"` ErrorKind::Invalid"
    );
}

#[test]
fn a_placeholder_as_an_attribute_or_tag_name_is_invalid() {
    assert_eq!(
        html_of("<b {{link}}>"),
        "error: line 1, column 4: `{{link}}` stands inside a tag; put it in a quoted attribute value or between tags ErrorKind::Invalid"
    );
}

#[test]
fn a_placeholder_inside_a_comment_is_invalid() {
    assert_eq!(
        html_of("<!-- {{link}} -->"),
        "error: line 1, column 6: `{{link}}` stands inside an HTML comment ErrorKind::Invalid"
    );
}

#[test]
fn a_placeholder_inside_the_scheme_of_a_url_is_invalid() {
    assert_eq!(
        html_of("<a href=\"java{{link}}\">x</a>"),
        "error: line 1, column 14: `{{link}}` stands in the scheme of a URL; put a `/`, `?`, `#` or a scheme with its `:` before it ErrorKind::Invalid"
    );
}

#[test]
fn a_colon_right_after_a_url_value_is_invalid() {
    assert_eq!(
        html_of("<a href=\"{{status}}:x\">x</a>"),
        "error: line 1, column 20: a `:` right after a value in a URL could make the value its scheme ErrorKind::Invalid"
    );
}

#[test]
fn a_section_that_ends_elsewhere_in_the_html_is_invalid() {
    assert_eq!(
        html_of("<ul>{{#items}}<li title=\"{{/items}}\"></ul>"),
        "error: line 1, column 5: `{{#items}}` ends elsewhere in the HTML than it starts; close every tag, quote and comment it opens inside it ErrorKind::Invalid"
    );
}

#[test]
fn render_text_takes_any_markup_as_it_is() {
    assert_eq!(
        text_of("<script>var x = \"{{link}}\"</script>"),
        "<script>var x = \"javascript:alert(1)\"</script>"
    );
}

#[test]
fn a_url_at_the_start_of_href_or_src_keeps_http_https_mailto_and_relative() {
    let output = printed(
        r#"    let t = template::parse("<a href=\"{{.}}\"></a><img src='{{.}}'>")?
    for url in ["https://a.example/x?q=1", "http://a.example", "mailto:ada@example.com", "/items/1", "items/1", "data:text/html,x", " JaVaScRiPt:alert(1)"] {
        println(template::render_html(t, url)?.render())
    }"#,
    );

    assert_eq!(
        output,
        [
            "<a href=\"https://a.example/x?q=1\"></a><img src='https://a.example/x?q=1'>",
            "<a href=\"http://a.example\"></a><img src='http://a.example'>",
            "<a href=\"mailto:ada@example.com\"></a><img src='mailto:ada@example.com'>",
            "<a href=\"/items/1\"></a><img src='/items/1'>",
            "<a href=\"items/1\"></a><img src='items/1'>",
            "<a href=\"#\"></a><img src='#'>",
            "<a href=\"#\"></a><img src='#'>",
        ]
        .join("\n")
    );
}

#[test]
fn a_list_of_lists_is_written_with_a_section_over_dot() {
    let output = printed(
        r#"    let t = template::parse("{{#rows}}[{{#.}}{{.}};{{/.}}]{{/rows}}")?
    println(template::render_text(t, {"rows": [["a", "b"], ["c"]]})?)"#,
    );

    assert_eq!(output, "[a;b;][c;]");
}

#[test]
fn a_template_built_by_hand_is_read_when_it_is_rendered() {
    let output = printed(
        r#"    let _ = template::render_text(Template { source: "{{#items}}" }, order())?"#,
    );

    assert_eq!(
        output,
        "error: line 1, column 1: `{{#items}}` is not closed; close it with `{{/items}}` ErrorKind::Invalid"
    );
}

#[test]
fn sections_nested_more_than_512_deep_are_invalid() {
    let output = printed(r#"    let _ = template::parse("{{#a}}".repeat(100000))?"#);

    assert_eq!(
        output,
        "error: line 1, column 3073: sections are nested more than 512 deep ErrorKind::Invalid"
    );
}

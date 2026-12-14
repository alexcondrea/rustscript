//! `std/html`: text escaped as an `<Html>` literal escapes it, and
//! character references read back.

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!("use std/html\n\nfn main() {{\n{body}\n}}\n")).unwrap_or_else(|error| error)
}

#[test]
fn escape_writes_what_an_html_literal_writes() {
    let output = printed(
        r#"    let text = "<a href=\"x\">Tom & 'Jerry'</a>"
    println("${"<p>${html::escape(text)}</p>" == <p>${text}</p>.render()} ${html::escape(text)}")"#,
    );

    assert_eq!(
        output,
        "true &lt;a href=&quot;x&quot;&gt;Tom &amp; &#39;Jerry&#39;&lt;/a&gt;"
    );
}

#[test]
fn unescape_reads_named_and_numbered_references() {
    let output = printed(
        r#"    println(html::unescape("&lt;b&gt; caf&eacute; &hellip; &#x1F600; &#233;"))"#,
    );

    assert_eq!(output, "<b> café … 😀 é");
}

#[test]
fn unescape_keeps_what_is_no_reference() {
    let output = printed(r#"    println(html::unescape("AT&T &unknown; &amp &#0;"))"#);

    assert_eq!(output, "AT&T &unknown; &amp &#0;");
}

#[test]
fn a_variable_named_html_is_not_the_module() {
    let output = printed(
        r#"    let name = "<i>"
    let html = <p>${name}</p>
    println("${html.render()} ${html::escape(name)}")"#,
    );

    assert_eq!(output, "<p>&lt;i&gt;</p> &lt;i&gt;");
}

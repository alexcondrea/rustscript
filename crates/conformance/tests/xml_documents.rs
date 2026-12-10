//! `std/xml`: documents read into a tree or into a type and written back;
//! a DOCTYPE, unknown entities and deep nesting are refused.

use rsc_conformance::run_source;

const TYPES: &str = r#"
pub enum Status { Open, Paid }
pub struct Line { pub sku: String, pub qty: Int, pub price: Decimal }
pub struct Price { pub currency: String, pub text: Decimal }
pub struct Invoice {
    pub id: Int,
    pub status: Status,
    pub customer: String,
    pub note: String?,
    pub total: Price,
    pub line: List<Line>,
    pub paid: Bool = false,
}
pub struct Tagged { pub tags: List<String> = ["new"] }
"#;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/xml::{{XmlElement, XmlNode, Error}}\nuse std/text\n{TYPES}\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

const INVOICE: &str = r#"    let raw = """<?xml version="1.0"?>
<!-- issued -->
<invoice id="7" status="Paid">
  <customer>Ada &amp; Co &#x1F600;</customer>
  <total currency="EUR">12.50</total>
  <line sku="a"><qty>2</qty><price>1.25</price></line>
  <line sku="b"><qty>1</qty><price>10.00</price></line>
</invoice>""""#;

#[test]
fn decode_reads_attributes_child_elements_repeats_and_text() {
    let output = printed(&format!(
        "{INVOICE}\n    println(\"${{xml::decode<Invoice>(raw)?}}\")"
    ));

    assert_eq!(
        output,
        r#"Invoice { id: 7, status: Status::Paid, customer: "Ada & Co 😀", note: None, total: Price { currency: "EUR", text: 12.50 }, line: [Line { sku: "a", qty: 2, price: 1.25 }, Line { sku: "b", qty: 1, price: 10.00 }], paid: false }"#
    );
}

#[test]
fn decode_names_the_field_whose_text_does_not_fit() {
    let output = printed(r#"    let _ = xml::decode<Invoice>("<invoice id=\"x\"/>")?"#);

    assert_eq!(
        output,
        "error: field `id`: expected Int, got \"x\" ErrorKind::Invalid"
    );
}

#[test]
fn encode_writes_each_field_as_a_child_element() {
    let output = printed(
        r#"    let line = Line { sku: "a<b", qty: 2, price: 1.25d }
    println(xml::encode(Price { currency: "EUR", text: 3.50d }, "total"))
    println(xml::encode([line], "lines"))"#,
    );

    assert_eq!(
        output,
        "<total><currency>EUR</currency>3.50</total>\n<lines><item><sku>a&lt;b</sku><qty>2</qty><price>1.25</price></item></lines>"
    );
}

#[test]
fn encode_and_decode_round_trip() {
    let output = printed(&format!(
        "{INVOICE}\n    let invoice = xml::decode<Invoice>(raw)?\n    println(\"${{xml::decode<Invoice>(xml::encode(invoice, \"invoice\"))? == invoice}}\")"
    ));

    assert_eq!(output, "true");
}

#[test]
fn parse_keeps_elements_attributes_and_text_in_order() {
    let output = printed(
        r#"    let root = xml::parse("<p class=\"x\">a <b>bold</b><![CDATA[ <raw> ]]></p>")?
    println("${root}")"#,
    );

    assert_eq!(
        output,
        r#"XmlElement { name: "p", attributes: {"class": "x"}, children: [XmlNode::Text("a "), XmlNode::Element(XmlElement { name: "b", attributes: {}, children: [XmlNode::Text("bold")] }), XmlNode::Text(" <raw> ")] }"#
    );
}

#[test]
fn build_escapes_text_and_attributes() {
    let output = printed(
        r#"    let root = XmlElement { name: "a", attributes: { "title": "1\"<\n" }, children: [XmlNode::Text("t&<"), XmlNode::Element(XmlElement { name: "b" })] }
    println(xml::build(root))
    println("${xml::parse(xml::build(root))? == root}")"#,
    );

    assert_eq!(
        output,
        "<a title=\"1&quot;&lt;&#10;\">t&amp;&lt;<b/></a>\ntrue"
    );
}

#[test]
fn build_refuses_a_name_that_is_not_xml() {
    let output = printed(r#"    println(xml::build(XmlElement { name: "1 a" }))"#);

    assert!(output.contains("`1 a` is not an XML name"), "{output}");
}

#[test]
fn a_doctype_is_refused() {
    let output = printed(
        r#"    let _ = xml::parse("<!DOCTYPE x [<!ENTITY e SYSTEM \"file:///etc/passwd\">]><x>&e;</x>")?"#,
    );

    assert_eq!(
        output,
        "error: line 1: a `<!DOCTYPE ...>` is not read: its entities could read files or grow without end ErrorKind::Invalid"
    );
}

#[test]
fn an_unknown_entity_is_refused() {
    let output = printed(r#"    let _ = xml::parse("<a>\n&foo;</a>")?"#);

    assert_eq!(
        output,
        "error: line 2: `&foo;` is not a character reference or one of `&amp;`, `&lt;`, `&gt;`, `&quot;`, `&apos;` ErrorKind::Invalid"
    );
}

#[test]
fn a_document_that_is_not_well_formed_is_invalid() {
    let output = printed(
        r#"    match xml::parse("<a><b></a>") {
        Ok(_) => (),
        Err(e) => println(e.message),
    }
    match xml::parse("<a/><b/>") {
        Ok(_) => (),
        Err(e) => println(e.message),
    }"#,
    );

    assert_eq!(
        output,
        "line 1: ill-formed document: expected `</b>`, but `</a>` was found\nline 1: a document has one root element"
    );
}

#[test]
fn elements_nested_too_deep_are_refused() {
    let output = printed(
        r#"    let raw = "<a>".repeat(600)
    let _ = xml::parse(raw)?"#,
    );

    assert!(
        output.contains("elements are nested more than 512 deep"),
        "{output}"
    );
}

#[test]
fn a_list_without_any_child_is_empty_or_its_default() {
    let output = printed(
        r#"    println("${xml::decode<Invoice>("<invoice id=\"1\" status=\"Open\"><customer>A</customer><total currency=\"EUR\">1</total></invoice>")?.line}")
    println("${xml::decode<Tagged>("<tagged/>")?}")"#,
    );

    assert_eq!(output, "[]\nTagged { tags: [\"new\"] }");
}

#[test]
fn encode_stops_at_a_value_that_xml_cannot_hold() {
    let output = printed(r#"    println(xml::encode(Bytes.from_utf8("a"), "data"))"#);

    assert!(output.contains("`xml::encode` cannot write"), "{output}");
}

//! `pub` on a field or a method keeps it inside its module: another module
//! reads, writes and builds only what is `pub`, and calls only the `pub`
//! methods. A single file is one module, so nothing there changes.

use rsc_conformance::{ProjectFixture, check_source};

const GEO: &str = r#"pub struct Point {
    x: Int,
    pub label: String,
}

pub struct Open {
    pub x: Int,
    note: String = "",
}

pub enum Shape {
    Dot { at: Int },
}

impl Point {
    pub fn new(x: Int) -> Point {
        Point { x: x, label: "p" }
    }

    fn secret(self) -> Int {
        self.x
    }

    fn zero() -> Int {
        0
    }

    pub fn shown(self) -> Int {
        self.secret() + Point.zero()
    }
}

pub fn origin() -> Point {
    Point { x: 0, label: "o" }
}

pub fn maybe() -> Point? {
    Some(origin())
}

pub fn dot() -> Shape {
    Shape::Dot { at: 1 }
}
"#;

fn errors_of_main(body: &str) -> Vec<(String, String)> {
    let main = format!("use geo::{{Point, Open, Shape}}\n\nfn main() {{\n    {body}\n}}\n");
    ProjectFixture::new(&[("app/src/main.rsx", &main), ("app/src/geo/geo.rsx", GEO)])
        .check()
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

fn error(message: &str, help: &str) -> Vec<(String, String)> {
    vec![(message.to_string(), help.to_string())]
}

const FIELD_HELP: &str = "add `pub` to the field, or use a `pub` method of `Point`";
const FIELD_ERROR: &str = "field `x` of `Point` is private to its module";

// --- fields ---

#[test]
fn private_field_is_not_read_outside_its_module() {
    assert_eq!(
        errors_of_main("let p = geo::origin()\n    println(\"${p.x}\")"),
        error(FIELD_ERROR, FIELD_HELP)
    );
}

#[test]
fn private_field_is_not_assigned_outside_its_module() {
    assert_eq!(
        errors_of_main("var p = geo::origin()\n    p.x = 3\n    println(\"${p.label}\")"),
        error(FIELD_ERROR, FIELD_HELP)
    );
}

#[test]
fn private_field_is_not_read_through_an_optional_chain_outside_its_module() {
    assert_eq!(
        errors_of_main("let p = geo::maybe()\n    println(\"${p?.x}\")"),
        error(FIELD_ERROR, FIELD_HELP)
    );
}

#[test]
fn private_field_is_not_named_in_a_struct_literal_outside_its_module() {
    assert_eq!(
        errors_of_main("let p = Point { x: 1, label: \"a\" }\n    println(\"${p.label}\")"),
        error(FIELD_ERROR, FIELD_HELP)
    );
}

#[test]
fn private_field_is_not_named_in_a_spread_update_outside_its_module() {
    assert_eq!(
        errors_of_main(
            "let p = geo::origin()\n    let q = Point { ...p, x: 2 }\n    println(\"${q.label}\")"
        ),
        error(FIELD_ERROR, FIELD_HELP)
    );
}

#[test]
fn spread_update_of_public_fields_copies_the_private_ones() {
    assert_eq!(
        errors_of_main(
            "let p = geo::origin()\n    let q = Point { ...p, label: \"b\" }\n    println(\"${q.label} ${q.shown()}\")"
        ),
        vec![]
    );
}

#[test]
fn struct_literal_without_a_private_field_says_it_is_built_inside_its_module() {
    assert_eq!(
        errors_of_main("let p = Point { label: \"a\" }\n    println(\"${p.label}\")"),
        error(
            "`Point` has private fields, so it is built inside its module",
            "call a `pub fn` of that module that returns a `Point`"
        )
    );
}

#[test]
fn private_field_with_a_default_may_be_left_out_outside_its_module() {
    assert_eq!(
        errors_of_main("let o = Open { x: 1 }\n    println(\"${o.x}\")"),
        vec![]
    );
}

#[test]
fn public_field_is_used_outside_its_module() {
    assert_eq!(
        errors_of_main("let p = geo::origin()\n    println(\"${p.label}\")"),
        vec![]
    );
}

#[test]
fn field_of_an_enum_variant_has_no_privacy() {
    assert_eq!(
        errors_of_main(
            "match geo::dot() {\n        Shape::Dot { at } => println(\"${at}\")\n    }"
        ),
        vec![]
    );
}

#[test]
fn private_field_is_used_inside_its_module() {
    assert_eq!(
        errors_of_main("let p = Point.new(4)\n    println(\"${p.shown()}\")"),
        vec![]
    );
}

#[test]
fn private_field_of_a_single_file_is_used_everywhere() {
    let source = "struct Point {\n    x: Int,\n}\n\nfn main() {\n    let p = Point { x: 1 }\n    println(\"${p.x}\")\n}\n";
    assert_eq!(check_source(source).len(), 0);
}

#[test]
fn private_field_of_a_package_is_not_read_by_the_app() {
    let fixture = ProjectFixture::new(&[
        (
            "app/rsc.toml",
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\nlabels = { path = \"../labels\" }\n",
        ),
        (
            "app/src/main.rsx",
            "use labels\n\nfn main() {\n    let label = labels::make()\n    println(label.text)\n}\n",
        ),
        (
            "labels/rsc.toml",
            "[package]\nname = \"labels\"\nversion = \"0.1.0\"\nkind = \"pure\"\n",
        ),
        (
            "labels/src/labels.rsx",
            "pub struct Label {\n    text: String,\n}\n\npub fn make() -> Label {\n    Label { text: \"a\" }\n}\n",
        ),
    ]);
    let messages: Vec<String> = fixture
        .check()
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(
        messages,
        vec!["field `text` of `Label` is private to its module".to_string()]
    );
}

// --- methods ---

#[test]
fn private_method_is_not_called_outside_its_module() {
    assert_eq!(
        errors_of_main("let p = geo::origin()\n    println(\"${p.secret()}\")"),
        error(
            "method `Point.secret` is private to its module",
            "add `pub` to the method"
        )
    );
}

#[test]
fn private_static_method_is_not_called_outside_its_module() {
    assert_eq!(
        errors_of_main("println(\"${Point.zero()}\")"),
        error(
            "method `Point.zero` is private to its module",
            "add `pub` to the method"
        )
    );
}

#[test]
fn public_method_is_called_outside_its_module() {
    assert_eq!(
        errors_of_main("println(\"${Point.new(1).shown()}\")"),
        vec![]
    );
}

#[test]
fn private_method_of_a_single_file_is_called_everywhere() {
    let source = "struct Point {\n    x: Int,\n}\n\nimpl Point {\n    fn double(self) -> Int {\n        self.x * 2\n    }\n}\n\nfn main() {\n    println(\"${Point { x: 1 }.double()}\")\n}\n";
    assert_eq!(check_source(source).len(), 0);
}

#[test]
fn private_extension_method_is_not_called_outside_its_module() {
    let shout = "pub fn loud() -> Int {\n    \"a\".shout()\n}\n\nimpl String {\n    fn shout(self) -> Int {\n        self.len()\n    }\n}\n";
    let fixture = ProjectFixture::new(&[
        (
            "app/src/main.rsx",
            "use text\n\nfn main() {\n    println(\"b\".shout())\n}\n",
        ),
        ("app/src/text/text.rsx", shout),
    ]);
    let found: Vec<(String, String)> = fixture
        .check()
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect();
    assert_eq!(
        found,
        error(
            "method `String.shout` is private to its module",
            "add `pub` to the method"
        )
    );
}

// --- methods of an interface impl ---

#[test]
fn pub_on_a_method_of_an_interface_impl_is_an_error() {
    let source = "interface Shape {\n    fn area(self) -> Int\n}\n\nstruct Circle {\n    r: Int,\n}\n\nimpl Shape for Circle {\n    pub fn area(self) -> Int {\n        self.r\n    }\n}\n\nfn main() {\n    println(\"${Circle { r: 1 }.area()}\")\n}\n";
    let found: Vec<(String, String)> = check_source(source)
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect();
    assert_eq!(
        found,
        error(
            "a method of `impl Shape for Circle` is as visible as `Shape`",
            "remove `pub`"
        )
    );
}

#[test]
fn method_of_an_interface_impl_is_called_outside_its_module() {
    let geometry = "pub interface Shape {\n    fn area(self) -> Int\n}\n\npub struct Circle {\n    pub r: Int,\n}\n\nimpl Shape for Circle {\n    fn area(self) -> Int {\n        self.r\n    }\n}\n";
    let fixture = ProjectFixture::new(&[
        (
            "app/src/main.rsx",
            "use geometry::{Circle}\n\nfn main() {\n    println(\"${Circle { r: 1 }.area()}\")\n}\n",
        ),
        ("app/src/geometry/geometry.rsx", geometry),
    ]);
    assert_eq!(fixture.check().len(), 0);
}

// --- what stays open ---

#[test]
fn standard_module_types_are_used_from_a_folder() {
    let web = "use std/http::{Request}\n\npub fn path() -> String {\n    let request = Request.get(\"/a?b=1\")\n    \"${request.path}${request.with_header(\"x\", \"y\").accepts_html()}\"\n}\n";
    let fixture = ProjectFixture::new(&[
        (
            "app/src/main.rsx",
            "use web\n\nfn main() {\n    println(web::path())\n}\n",
        ),
        ("app/src/web/web.rsx", web),
    ]);
    let found: Vec<String> = fixture
        .check()
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn json_decode_fills_private_fields_of_a_type_of_another_module() {
    let vault = "pub struct Secret {\n    code: Int,\n}\n\npub fn code(secret: Secret) -> Int {\n    secret.code\n}\n";
    let main = "use std/json\nuse vault::{Secret}\n\nfn main() {\n    match json::decode<Secret>(\"{\\\"code\\\": 7}\") {\n        Ok(secret) => println(\"${vault::code(secret)} ${json::encode(secret)}\"),\n        Err(error) => println(\"${error}\"),\n    }\n}\n";
    let fixture = ProjectFixture::new(&[
        ("app/src/main.rsx", main),
        ("app/src/vault/vault.rsx", vault),
    ]);
    assert_eq!(fixture.run(), Ok("7 {\"code\":7}".to_string()));
}

// --- private types in a `pub` signature ---

fn errors_of_module(geo: &str) -> Vec<(String, String)> {
    ProjectFixture::new(&[
        ("app/src/main.rsx", "fn main() {\n    println(\"ok\")\n}\n"),
        ("app/src/geo/geo.rsx", geo),
    ])
    .check()
    .into_iter()
    .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
    .collect()
}

fn leak(name: &str) -> Vec<(String, String)> {
    error(
        &format!("`{name}` is `pub` but uses `Secret`, which is private to its module"),
        "add `pub` to `Secret`",
    )
}

#[test]
fn pub_function_returning_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub fn leak() -> Secret {\n    Secret { v: 1 }\n}\n"
        ),
        leak("leak")
    );
}

#[test]
fn pub_function_taking_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub fn take(secret: Secret) -> Int {\n    secret.v\n}\n"
        ),
        leak("take")
    );
}

#[test]
fn private_type_inside_a_list_in_a_pub_signature_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub fn all() -> List<Secret> {\n    []\n}\n"
        ),
        leak("all")
    );
}

#[test]
fn private_type_inside_an_optional_in_a_pub_signature_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub fn maybe() -> Secret? {\n    None\n}\n"
        ),
        leak("maybe")
    );
}

#[test]
fn pub_method_of_a_pub_type_returning_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub struct Open {\n    pub n: Int,\n}\n\nimpl Open {\n    pub fn secret(self) -> Secret {\n        Secret { v: self.n }\n    }\n}\n"
        ),
        leak("secret")
    );
}

#[test]
fn pub_field_of_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub struct Open {\n    pub inner: Secret,\n}\n"
        ),
        leak("inner")
    );
}

#[test]
fn private_type_in_a_private_function_is_fine() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\nfn inside() -> Secret {\n    Secret { v: 1 }\n}\n\npub fn open() -> Int {\n    inside().v\n}\n"
        ),
        Vec::new()
    );
}

#[test]
fn pub_method_of_a_private_type_is_fine() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\nimpl Secret {\n    pub fn again(self) -> Secret {\n        self\n    }\n}\n"
        ),
        Vec::new()
    );
}

#[test]
fn pub_type_in_a_pub_signature_is_fine() {
    assert_eq!(
        errors_of_module(
            "pub struct Secret {\n    pub v: Int,\n}\n\npub fn leak() -> Secret {\n    Secret { v: 1 }\n}\n"
        ),
        Vec::new()
    );
}

#[test]
fn private_type_in_a_pub_function_of_a_single_file_is_fine() {
    assert_eq!(
        check_source(
            "struct Secret {\n    v: Int,\n}\n\npub fn leak() -> Secret {\n    Secret { v: 1 }\n}\n"
        )
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect::<Vec<_>>(),
        Vec::<String>::new()
    );
}

// --- private types in a `pub` enum ---

#[test]
fn pub_enum_tuple_variant_of_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub enum Shape {\n    Hidden(Secret),\n    Plain,\n}\n"
        ),
        leak("Shape")
    );
}

#[test]
fn pub_enum_struct_variant_of_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub enum Shape {\n    Hidden { inner: Secret },\n}\n"
        ),
        leak("Shape")
    );
}

#[test]
fn pub_enum_variant_of_a_private_type_in_a_nested_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub enum Shape {\n    Many(Map<String, List<Secret?>>),\n}\n"
        ),
        leak("Shape")
    );
}

#[test]
fn pub_enum_variant_of_a_private_type_in_a_function_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub enum Shape {\n    Make(fn() -> Secret),\n}\n"
        ),
        leak("Shape")
    );
}

#[test]
fn private_enum_variant_of_a_private_type_is_fine() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\nenum Shape {\n    Hidden(Secret),\n}\n"
        ),
        Vec::new()
    );
}

#[test]
fn pub_enum_variant_of_a_pub_type_is_fine() {
    assert_eq!(
        errors_of_module(
            "pub struct Secret {\n    pub v: Int,\n}\n\npub enum Shape {\n    Hidden(Secret),\n}\n"
        ),
        Vec::new()
    );
}

// --- private types in a `pub` const ---

#[test]
fn pub_const_of_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub const ORIGIN: Secret = Secret { v: 0 }\n"
        ),
        leak("ORIGIN")
    );
}

#[test]
fn private_const_of_a_private_type_is_fine() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\nconst ORIGIN: Secret = Secret { v: 0 }\n"
        ),
        Vec::new()
    );
}

#[test]
fn pub_const_of_a_private_type_in_a_single_file_is_fine() {
    assert_eq!(
        check_source(
            "struct Secret {\n    v: Int,\n}\n\npub const ORIGIN: Secret = Secret { v: 0 }\n\nfn main() {}\n"
        )
        .iter()
        .map(|diagnostic| diagnostic.message.clone())
        .collect::<Vec<_>>(),
        Vec::<String>::new()
    );
}

#[test]
fn pub_interface_method_returning_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub interface Source {\n    fn secret(self) -> Secret\n}\n"
        ),
        leak("secret")
    );
}

#[test]
fn pub_interface_method_taking_a_private_type_is_an_error() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\npub interface Sink {\n    fn take(self, secret: Secret) -> Int\n}\n"
        ),
        leak("take")
    );
}

#[test]
fn private_interface_method_using_a_private_type_is_fine() {
    assert_eq!(
        errors_of_module(
            "struct Secret {\n    pub v: Int,\n}\n\ninterface Source {\n    fn secret(self) -> Secret\n}\n"
        ),
        Vec::new()
    );
}

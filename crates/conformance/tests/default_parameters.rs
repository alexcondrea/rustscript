//! A default is written once and worked out at the call, before the other
//! arguments have a meaning: it cannot read another parameter.

use rsc_conformance::{check_source, run_source};

const MESSAGE: &str = "a default value cannot use another parameter";

fn errors(source: &str) -> Vec<(String, String)> {
    check_source(source)
        .into_iter()
        .map(|diagnostic| (diagnostic.message, diagnostic.help.unwrap_or_default()))
        .collect()
}

fn refused(name: &str) -> Vec<(String, String)> {
    vec![(
        MESSAGE.to_string(),
        format!("give `{name}` a constant default or pass it at the call"),
    )]
}

#[test]
fn function_default_naming_another_parameter_is_an_error() {
    let source = "fn f(a: Int, b: Int = a) -> Int {\n    a + b\n}\n\nfn main() {\n    println(\"${f(1)}\")\n}\n";

    assert_eq!(errors(source), refused("b"));
}

#[test]
fn default_using_another_parameter_in_an_expression_is_an_error() {
    let source = "fn f(a: Int, b: Int = a + 1) -> Int {\n    a + b\n}\n";

    assert_eq!(errors(source), refused("b"));
}

#[test]
fn method_default_naming_another_parameter_is_an_error() {
    let source = "struct S {\n    n: Int,\n}\n\nimpl S {\n    fn add(self, a: Int, b: Int = a) -> Int {\n        self.n + a + b\n    }\n}\n";

    assert_eq!(errors(source), refused("b"));
}

#[test]
fn interface_method_default_naming_another_parameter_is_an_error() {
    let source = "interface Shape {\n    fn scale(self, a: Int, b: Int = a) -> Int\n}\n";

    assert_eq!(errors(source), refused("b"));
}

#[test]
fn capability_method_default_naming_another_parameter_is_an_error() {
    let source = "capability Log {\n    fn write(a: Int, b: Int = a)\n}\n";

    assert_eq!(errors(source), refused("b"));
}

#[test]
fn constant_default_is_fine() {
    let source = "fn f(a: Int, b: Int = 2) -> Int {\n    a + b\n}\n\nfn main() {\n    println(\"${f(1)}\")\n}\n";

    assert_eq!(run_source(source), Ok("3".to_string()));
}

#[test]
fn default_names_its_const_even_when_the_caller_has_a_local_of_that_name() {
    let source = "const step: Int = 2\n\nfn add(x: Int, by: Int = step) -> Int {\n    x + by\n}\n\nfn main() {\n    let step = 100\n    println(\"${add(1)} ${step}\")\n}\n";

    assert_eq!(run_source(source).unwrap().trim(), "3 100");
}

#[test]
fn default_in_another_module_names_that_modules_private_const() {
    use rsc_conformance::ProjectFixture;
    let limits = "const cap_default: Int = 5\n\npub fn capped(n: Int, cap: Int = cap_default) -> Int {\n    n * cap\n}\n";
    let main = "use limits\n\nfn main() {\n    let cap_default = 100\n    println(\"${limits::capped(2)} ${cap_default}\")\n}\n";
    let project = ProjectFixture::new(&[
        ("app/src/main.rsx", main),
        ("app/src/limits/limits.rsx", limits),
    ]);

    assert_eq!(project.run().unwrap_or_else(|e| e), "10 100");
}

#[test]
fn struct_field_default_names_its_const_even_when_the_caller_has_a_local_of_that_name() {
    let source = "const step: Int = 2\n\nstruct S {\n    n: Int = step,\n}\n\nfn main() {\n    let step = 100\n    let s = S {}\n    println(\"${s.n} ${step}\")\n}\n";

    assert_eq!(run_source(source).unwrap().trim(), "2 100");
}

#[test]
fn method_call_fills_a_left_out_default() {
    let source = "struct A {}\n\nimpl A {\n    fn f(self, m: Int, n: Int = 3) -> Int {\n        m * 100 + n\n    }\n}\n\nfn main() {\n    let a = A {}\n    println(\"${a.f(1)} ${a.f(1, 4)}\")\n}\n";

    assert_eq!(run_source(source).unwrap().trim(), "103 104");
}

#[test]
fn method_of_an_interface_impl_fills_a_left_out_default() {
    let source = "interface Scaled {\n    fn scale(self, m: Int, n: Int = 3) -> Int\n}\n\nstruct A {}\n\nimpl Scaled for A {\n    fn scale(self, m: Int, n: Int = 3) -> Int {\n        m * 100 + n\n    }\n}\n\nfn main() {\n    let a = A {}\n    println(\"${a.scale(1)}\")\n}\n";

    assert_eq!(run_source(source).unwrap().trim(), "103");
}

#[test]
fn interface_dispatch_fills_the_default_the_interface_declares() {
    let source = "interface Scaled {\n    fn scale(self, m: Int, n: Int = 3) -> Int\n}\n\nstruct A {}\n\nimpl Scaled for A {\n    fn scale(self, m: Int, n: Int = 7) -> Int {\n        m * 100 + n\n    }\n}\n\nfn main() {\n    let a: Scaled = A {}\n    println(\"${a.scale(1)}\")\n}\n";

    assert_eq!(run_source(source).unwrap().trim(), "103");
}

#[test]
fn optional_chain_method_call_fills_a_left_out_default() {
    let source = "struct A {}\n\nimpl A {\n    fn f(self, m: Int, n: Int = 3) -> Int {\n        m * 100 + n\n    }\n}\n\nfn main() {\n    let a: A? = Some(A {})\n    println(\"${a?.f(1) ?? 0}\")\n}\n";

    assert_eq!(run_source(source).unwrap().trim(), "103");
}

#[test]
fn method_default_names_its_const_even_when_the_caller_has_a_local_of_that_name() {
    let source = "const step: Int = 2\n\nstruct A {}\n\nimpl A {\n    fn f(self, n: Int = step) -> Int {\n        n\n    }\n}\n\nfn main() {\n    let step = 100\n    let a = A {}\n    println(\"${a.f()} ${step}\")\n}\n";

    assert_eq!(run_source(source).unwrap().trim(), "2 100");
}

#[test]
fn method_default_in_another_module_names_that_modules_private_const() {
    use rsc_conformance::ProjectFixture;
    let limits = "const cap_default: Int = 5\n\npub struct Limit {}\n\nimpl Limit {\n    pub fn capped(self, n: Int, cap: Int = cap_default) -> Int {\n        n * cap\n    }\n}\n\npub fn limit() -> Limit {\n    Limit {}\n}\n";
    let main = "use limits\n\nfn main() {\n    let cap_default = 100\n    println(\"${limits::limit().capped(2)} ${cap_default}\")\n}\n";
    let project = ProjectFixture::new(&[
        ("app/src/main.rsx", main),
        ("app/src/limits/limits.rsx", limits),
    ]);

    assert_eq!(project.run().unwrap_or_else(|e| e), "10 100");
}

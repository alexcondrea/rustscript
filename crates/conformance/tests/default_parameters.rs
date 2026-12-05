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

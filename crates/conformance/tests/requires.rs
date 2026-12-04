//! A function or method can declare what its arguments must satisfy:
//! `requires <condition> else "<message>"` after the signature.

#[test]
fn formatter_writes_each_requires_line_under_the_signature_and_round_trips() {
    let source = "pub fn range(low:Int,high:Int)->Int !Log requires low>=0 else \"low is not negative\" requires (high>low) && true else \"high is above low\" { high-low }\n";
    let formatted = rsc_fmt::format_source(source).expect("the formatter reads the source");

    assert_eq!(
        formatted,
        "pub fn range(low: Int, high: Int) -> Int !Log\n    requires low >= 0 else \"low is not negative\"\n    requires high > low && true else \"high is above low\"\n{\n    high - low\n}\n"
    );
}

#[test]
fn formatter_output_is_stable() {
    let formatted = "impl String {\n    pub fn split(self, sep: String) -> List<String>\n        requires sep != \"\" else \"the characters of a string are `text.chars()`\"\n}\n";

    assert_eq!(
        rsc_fmt::format_source(formatted).expect("the formatter reads the source"),
        formatted
    );
}

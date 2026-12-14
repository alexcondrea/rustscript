use badge_pkg::{AcademicFormatter, Formatter}
use slug_leaf::{Slug}
use std/text

pub fn format_degree_badge(fmt: Formatter, title: String) -> String {
    let slug = slug_leaf::slugify(title)
    badge_pkg::render_badge(fmt, title, slug)
}

pub fn register_degree(title: String) -> String !Slug {
    Slug.unique(title)
}

pub fn main() {
    let fmt = AcademicFormatter {}
    println(format_degree_badge(fmt, "Computer Science & AI (Honours)!"))
}

test "a plain function of the leaf runs as it is" {
    let fmt = AcademicFormatter {}
    let badge = format_degree_badge(fmt, "Mathematics")
    assert_eq(badge, "BSc · Mathematics [mathematics]")
}

test "a capability of the leaf is replaced in a test" {
    mock Slug {
        unique(title) => "mocked-${title.to_lower()}"
    } in {
        assert_eq(register_degree("Mathematics"), "mocked-mathematics")
    }
}

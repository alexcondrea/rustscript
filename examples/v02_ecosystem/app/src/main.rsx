use badge_pkg::{AcademicFormatter, Formatter, render_badge}
use slug_leaf::Slug

pub fn format_degree_badge(fmt: Formatter, title: String) -> String !Slug {
    let slug = Slug.slugify(title)
    render_badge(fmt, title, slug)
}

pub fn main() -> String !Slug {
    let fmt = AcademicFormatter {}
    format_degree_badge(fmt, "Computer Science & AI (Honours)!")
}

test "mock Slug works cleanly with pure Formatter interface" {
    mock Slug {
        slugify(title) => "mocked-${title.to_lower()}"
    } in {
        let fmt = AcademicFormatter {}
        let badge = format_degree_badge(fmt, "Mathematics")
        assert_eq(badge, "BSc · Mathematics [mocked-mathematics]")
    }
}

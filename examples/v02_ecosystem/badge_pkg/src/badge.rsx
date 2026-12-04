use std/text

pub interface Formatter {
    fn format_title(self, raw: String) -> String
}

pub struct AcademicFormatter {}

impl Formatter for AcademicFormatter {
    pub fn format_title(self, raw: String) -> String {
        "BSc · ${raw.trim()}"
    }
}

pub fn render_badge(fmt: Formatter, title: String, slug: String) -> String {
    let label = fmt.format_title(title)
    "${label} [${slug}]"
}

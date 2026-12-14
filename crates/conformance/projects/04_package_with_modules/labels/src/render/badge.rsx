pub struct Badge {
    pub label: String,
    pub width: Int,
}

pub fn badge(text: String) -> Badge {
    let label = "[${text}]"
    Badge { label: label, width: label.len() }
}

pub fn width(badge: Badge) -> Int {
    badge.width
}

use render::{Badge}
use std/text

pub fn shown(text: String) -> String {
    let badge: Badge = render::badge(trimmed(text))
    badge.label
}

fn trimmed(text: String) -> String {
    text.trim()
}

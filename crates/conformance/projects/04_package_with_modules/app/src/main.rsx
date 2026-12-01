// expect: [ok] Badge { label: "[ok]", width: 4 } 4
use labels
use labels/render::{Badge}

pub fn main() -> String {
    let badge: Badge = render::badge("ok")
    "${labels::shown(" ok ")} ${badge} ${render::width(badge)}"
}

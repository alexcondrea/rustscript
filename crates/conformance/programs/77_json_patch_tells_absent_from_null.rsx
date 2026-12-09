// expect: Absent Null Set(x) | field `note`: expected String, got 5 | {"note":null}
use std/json::{Patch}
use std/list

pub struct DegreePatch { pub title: Patch<String>, pub note: Patch<String> }

fn shown(patch: Patch<String>) -> String {
    match patch {
        Patch::Absent => "Absent",
        Patch::Null => "Null",
        Patch::Set(value) => "Set(${value})",
    }
}

pub fn main() {
    let notes = for raw in ["{}", "{\"note\": null}", "{\"note\": \"x\"}"] {
        match json::decode<DegreePatch>(raw) {
            Ok(patch) => shown(patch.note),
            Err(error) => error.message,
        }
    }
    let wrong = match json::decode<DegreePatch>("{\"note\": 5}") {
        Ok(_) => "decoded",
        Err(error) => error.message,
    }
    let encoded = json::encode(DegreePatch { title: Patch::Absent, note: Patch::Null })
    println("${notes.join(" ")} | ${wrong} | ${encoded}")
}

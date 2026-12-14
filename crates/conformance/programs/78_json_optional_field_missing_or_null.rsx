// expect: None None Some(x) | {"name":"a","nick":null}
use std/json
pub struct Person { pub name: String, pub nick: String? }

fn shown(raw: String) -> String {
    match json::decode<Person>(raw) {
        Ok(person) => match person.nick {
            Some(nick) => "Some(${nick})",
            None => "None",
        },
        Err(error) => "error: ${error.message}",
    }
}

pub fn main() {
    let missing = shown("{\"name\": \"a\"}")
    let null = shown("{\"name\": \"a\", \"nick\": null}")
    let set = shown("{\"name\": \"a\", \"nick\": \"x\"}")
    println("${missing} ${null} ${set} | ${json::encode(Person { name: "a", nick: None })}")
}

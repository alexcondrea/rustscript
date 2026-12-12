use text_leaf::{Stats, Error}
use text_leaf/words::{Word}
use std/list
use std/errors::{ErrorKind}

fn count(input: String) -> Stats {
    text_leaf::stats(input)
}

pub fn longest_word(input: String) -> String {
    let found: Word? = words::longest(words::split(input))
    found?.text ?? "-"
}

pub fn sum(left: String, right: String) -> Result<Int, Error> {
    Ok(text_leaf::number(left)? + text_leaf::number(right)?)
}

fn kind_of(outcome: Result<Int, Error>) -> String {
    match outcome {
        Ok(found) => "found ${found}",
        Err(error) => match error.kind {
            ErrorKind::Invalid => "Invalid",
            ErrorKind::NotFound => "NotFound",
            ErrorKind::Conflict => "Conflict",
            ErrorKind::Internal => "Internal",
        },
    }
}

pub fn kind_of_a_lookup_that_finds_nothing() -> String {
    kind_of(text_leaf::lookup("two"))
}

pub fn kind_of_a_sum_that_is_no_number() -> String {
    kind_of(sum("1", "x"))
}

pub fn call_missing() -> String {
    text_leaf::missing("x")
}

pub fn call_broken() -> String {
    text_leaf::broken("x")
}

pub fn main() {
    let counted = count("one two three")
    let shouts = for word in ["a", "b"] {
        text_leaf::shout(word)
    }
    println("${text_leaf::shout("hi")} ${counted.words}/${counted.letters} ${longest_word("a bbb cc")} ${shouts.join("")} ${text_leaf::repeat("ab")} ${text_leaf::repeat("ab", 3)}")
}

test "a plain function of a leaf runs in a test without a mock" {
    assert_eq(text_leaf::shout("quiet"), "QUIET")
}

test "a function of a leaf module returns the type of that module" {
    let found = words::split("to be")
    let lengths = for word in found {
        word.length
    }
    assert_eq(lengths, [2, 2])
}

test "an error of the library arrives as the shared Error" {
    let outcome = match sum("1", "x") {
        Ok(total) => "${total}",
        Err(error) => error.message,
    }
    assert_eq(outcome, "`x` is not a number")
}

pub fn repeat_none() -> String {
    var n = 1 - 1
    text_leaf::repeat("a", n)
}

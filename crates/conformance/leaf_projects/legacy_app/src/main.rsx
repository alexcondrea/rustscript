use legacy_leaf::{Legacy}

fn reversed() -> String !Legacy {
    Legacy.reverse("abc")
}

pub fn main() !Legacy {
    println(reversed())
}

test "the capability of an older leaf is replaced in a test" {
    mock Legacy {
        reverse(text) => "<${text}>"
    } in {
        assert_eq(reversed(), "<abc>")
    }
}

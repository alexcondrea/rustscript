use legacy_leaf::{Legacy}

pub fn main() -> String !Legacy {
    Legacy.reverse("abc")
}

test "the capability of an older leaf is replaced in a test" {
    mock Legacy {
        reverse(text) => "<${text}>"
    } in {
        assert_eq(main(), "<abc>")
    }
}

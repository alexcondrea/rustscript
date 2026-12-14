//! Names a Rust author reaches for, and what RustScript has in their place.
//! One table, so that every diagnostic that meets such a name says the same.

/// The RustScript type that stands where Rust has `name`.
const RUST_TYPE_NAMES: &[(&str, &str)] = &[
    ("BTreeMap", "Map<K, V>"),
    ("HashMap", "Map<K, V>"),
    ("Option", "T?"),
    ("Vec", "List<T>"),
    ("VecDeque", "List<T>"),
    ("bool", "Bool"),
    ("char", "String"),
    ("f32", "Float"),
    ("f64", "Float"),
    ("i128", "Int"),
    ("i16", "Int"),
    ("i32", "Int"),
    ("i64", "Int"),
    ("i8", "Int"),
    ("isize", "Int"),
    ("str", "String"),
    ("string", "String"),
    ("u128", "Int"),
    ("u16", "Int"),
    ("u32", "Int"),
    ("u64", "Int"),
    ("u8", "Int"),
    ("usize", "Int"),
];

/// `Some("Map<K, V>")` for `HashMap`, `Some("Int")` for `i64`, `None` for a
/// name that is not a Rust type with a RustScript counterpart.
pub fn rustscript_type_for(rust_name: &str) -> Option<&'static str> {
    RUST_TYPE_NAMES
        .iter()
        .find(|(name, _)| *name == rust_name)
        .map(|(_, rustscript)| *rustscript)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_collection_and_number_names_map_to_the_rustscript_type() {
        let found: Vec<Option<&str>> = ["HashMap", "Vec", "Option", "usize", "f32", "bool", "str"]
            .into_iter()
            .map(rustscript_type_for)
            .collect();

        assert_eq!(
            found,
            vec![
                Some("Map<K, V>"),
                Some("List<T>"),
                Some("T?"),
                Some("Int"),
                Some("Float"),
                Some("Bool"),
                Some("String")
            ]
        );
    }

    #[test]
    fn rustscript_type_names_are_not_in_the_table() {
        assert_eq!(rustscript_type_for("Int"), None);
    }
}

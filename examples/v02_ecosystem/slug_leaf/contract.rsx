// A plain function of the leaf: pure, called as `slug_leaf::slugify(title)`.
pub fn slugify(title: String) -> String

// A capability of the leaf: `unique` counts how often it saw a slug, which is
// an effect, so its callers say `!Slug` and a test replaces it with `mock`.
pub capability Slug {
    fn unique(title: String) -> String !Slug
}

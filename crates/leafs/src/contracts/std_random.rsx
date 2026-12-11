pub capability Random {
    // A whole number from `start` up to, but not including, `end`, as the
    // range `start..end` counts.
    fn int(start: Int, end: Int) -> Int
        requires end > start else "the range `start..end` holds at least one number: `end` is greater than `start`"
    // A float from 0.0 up to, but not including, 1.0.
    fn float() -> Float
    // One element, each as likely; `None` for an empty list.
    fn choice<T>(items: List<T>) -> T?
    // The elements in a random order, every order as likely.
    fn shuffle<T>(items: List<T>) -> List<T>
    // `count` random bytes, fit for keys, nonces and secrets.
    fn bytes(count: Int) -> Bytes
        requires count >= 0 && count <= 1073741824 else "`count` is the number of bytes to make, from 0 up to 1073741824 (1 GiB)"
}

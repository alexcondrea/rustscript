pub capability Clock {
    fn now() -> DateTime
    fn unix_ms() -> Int
    fn sleep_ms(ms: Int)
    // Never goes back, unlike `now()`: the difference of two readings is
    // the time that passed between them.
    fn monotonic() -> Duration
    // The zone the machine is set to; UTC when it has none.
    fn local_zone() -> Zone
}

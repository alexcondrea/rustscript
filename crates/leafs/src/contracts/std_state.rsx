// Values kept by name for as long as the program runs, shared by every
// request of the server and every `concurrent` task: counters, caches,
// settings loaded once. Each name holds one type; `T` is the type of the
// call (`let hits: Int? = State.get("hits")`).
pub capability State {
    // The value under `name`, `None` before anything was stored there.
    fn get<T>(name: String) -> T?
    // Stores `value` under `name`, after a running `update` of it ends.
    fn set<T>(name: String, value: T)
    // Stores `change(old)` under `name` and answers it, where `old` is the
    // value stored there or `initial`. No other `update` or `set` of the
    // name runs in between, so `State.update("hits", 0, fn(n) { n + 1 })`
    // counts every request.
    fn update<T>(name: String, initial: T, change: fn(T) -> T) -> T
    // The value under `name`; when there is none, `init()` runs once and
    // its value is stored and answered. Callers that come while it runs
    // wait for it instead of running it again.
    fn get_or_init<T>(name: String, init: fn() -> T) -> T
}

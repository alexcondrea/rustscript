impl<T> List {
    pub fn all(self, f: fn(T) -> Bool) -> Bool
    pub fn any(self, f: fn(T) -> Bool) -> Bool
    pub fn chunk(self, size: Int) -> List<List<T>>
        requires size >= 1 else "a chunk holds one element or more"
    pub fn find(self, f: fn(T) -> Bool) -> T?
    pub fn fold<A>(self, init: A, f: fn(A, T) -> A) -> A
    pub fn group_by<K: Equatable>(self, f: fn(T) -> K) -> Map<K, List<T>>
    pub fn heap_pop<K: Ordered>(self, key: fn(T) -> K) -> List<T>
    pub fn heap_push<K: Ordered>(self, x: T, key: fn(T) -> K) -> List<T>
    pub fn is_empty(self) -> Bool
    pub fn reverse(self) -> List<T>
    pub fn slice(self, start: Int, end: Int = 9223372036854775807) -> List<T>
        requires start >= 0 else "positions count elements from 0"
        requires end >= start else "the end of a slice comes at or after its start"
    pub fn sort_by(self, f: fn(T, T) -> Int) -> List<T>
    pub fn sort_by_key<K: Ordered>(self, f: fn(T) -> K) -> List<T>
}

impl<T: Equatable> List {
    pub fn contains(self, x: T) -> Bool
    pub fn dedupe(self) -> List<T>
    pub fn index_of(self, x: T) -> Int?
}

impl<T: Ordered> List {
    pub fn binary_search(self, x: T) -> (Int, Bool)
    pub fn is_sorted(self) -> Bool
    pub fn max(self) -> T?
    pub fn min(self) -> T?
}

impl List<Int> {
    pub fn sum(self) -> Int
}

impl List<Float> {
    pub fn sum(self) -> Float
}

impl List<Decimal> {
    pub fn sum(self) -> Decimal
}

impl List<String> {
    pub fn join(self, sep: String) -> String
}

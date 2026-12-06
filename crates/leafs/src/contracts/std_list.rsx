impl<T> List {
    pub fn all(self, f: fn(T) -> Bool) -> Bool
    pub fn any(self, f: fn(T) -> Bool) -> Bool
    pub fn find(self, f: fn(T) -> Bool) -> T?
    pub fn fold<A>(self, init: A, f: fn(A, T) -> A) -> A
    pub fn group_by<K: Equatable>(self, f: fn(T) -> K) -> Map<K, List<T>>
    pub fn is_empty(self) -> Bool
    pub fn sort_by(self, f: fn(T, T) -> Int) -> List<T>
    pub fn sort_by_key<K: Ordered>(self, f: fn(T) -> K) -> List<T>
}

impl<T: Equatable> List {
    pub fn contains(self, x: T) -> Bool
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

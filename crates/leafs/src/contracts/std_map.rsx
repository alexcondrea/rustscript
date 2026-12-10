impl<K: Equatable, V> Map {
    pub fn contains_key(self, key: K) -> Bool
}

impl<K, V> Map {
    pub fn is_empty(self) -> Bool
    pub fn keys(self) -> List<K>
    pub fn merge(self, other: Map<K, V>) -> Map<K, V>
    pub fn values(self) -> List<V>
}

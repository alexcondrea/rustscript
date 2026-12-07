impl String {
    pub fn chars(self) -> List<String>
    pub fn contains(self, part: String) -> Bool
    pub fn ends_with(self, end: String) -> Bool
    pub fn is_empty(self) -> Bool
    pub fn replace(self, from: String, to: String) -> String
        requires from != "" else "to put text between the characters, write `text.chars().join(to)`"
    pub fn split(self, sep: String) -> List<String>
        requires sep != "" else "the characters of a string are `text.chars()`"
    pub fn starts_with(self, start: String) -> Bool
    pub fn to_lower(self) -> String
    pub fn to_upper(self) -> String
    pub fn trim(self) -> String
}

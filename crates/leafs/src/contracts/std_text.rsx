impl String {
    pub fn capitalize(self) -> String
    pub fn chars(self) -> List<String>
    pub fn code_points(self) -> List<Int>
    pub fn contains(self, part: String) -> Bool
    pub fn count(self, part: String) -> Int
        requires part != "" else "the number of characters is `text.len()`"
    pub fn ends_with(self, end: String) -> Bool
    pub fn equals_ignore_case(self, other: String) -> Bool
    pub fn index_of(self, part: String) -> Int?
    pub fn is_digit(self) -> Bool
    pub fn is_empty(self) -> Bool
    pub fn is_letter(self) -> Bool
    pub fn is_lower(self) -> Bool
    pub fn is_punctuation(self) -> Bool
    pub fn is_upper(self) -> Bool
    pub fn is_whitespace(self) -> Bool
    pub fn last_index_of(self, part: String) -> Int?
    // The lines of the text without their `\n` or `\r\n`; a line break at
    // the end starts no empty line.
    pub fn lines(self) -> List<String>
    pub fn pad_end(self, width: Int, fill: String = " ") -> String
        requires fill.len() == 1 else "the text is padded with one character, such as `\" \"` or `\"0\"`"
    pub fn pad_start(self, width: Int, fill: String = " ") -> String
        requires fill.len() == 1 else "the text is padded with one character, such as `\" \"` or `\"0\"`"
    pub fn quote(self) -> String
    pub fn repeat(self, count: Int) -> String
        requires count >= 0 else "a text is repeated zero or more times"
    pub fn replace(self, from: String, to: String, limit: Int = 9223372036854775807) -> String
        requires from != "" else "to put text between the characters, write `text.chars().join(to)`"
        requires limit >= 0 else "`limit` is how many occurrences to replace, zero or more"
    pub fn slice(self, start: Int, end: Int = 9223372036854775807) -> String
        requires start >= 0 else "positions count characters from 0"
        requires end >= start else "the end of a slice comes at or after its start"
    pub fn split(self, sep: String, limit: Int = 9223372036854775807) -> List<String>
        requires sep != "" else "the characters of a string are `text.chars()`"
        requires limit >= 1 else "`limit` is the most pieces to return, one or more"
    pub fn split_once(self, sep: String) -> (String, String)?
        requires sep != "" else "the first character is `text.slice(0, 1)`"
    pub fn starts_with(self, start: String) -> Bool
    pub fn to_lower(self) -> String
    pub fn to_upper(self) -> String
    pub fn trim(self, chars: String = "\t\n\u{b}\u{c}\r \u{85}\u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}") -> String
    pub fn trim_end(self, chars: String = "\t\n\u{b}\u{c}\r \u{85}\u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}") -> String
    pub fn trim_prefix(self, prefix: String) -> String
    pub fn trim_start(self, chars: String = "\t\n\u{b}\u{c}\r \u{85}\u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}") -> String
    pub fn trim_suffix(self, suffix: String) -> String
    pub fn unquote(self) -> String?
    pub fn words(self) -> List<String>
}

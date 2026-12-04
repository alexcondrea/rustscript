// The JSON codec, built into the compiler. `Json` is the type of a JSON
// value whose shape is not known in advance; it needs no import.
pub fn encode<T>(val: T) -> String
pub fn decode<T>(raw: String) -> Result<T, String>
pub fn parse(raw: String) -> Result<Json, String>

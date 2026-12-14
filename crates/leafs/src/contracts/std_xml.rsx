pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
    pub cause: Error? = None,
}

// An element of an XML document: its name and its attributes as written
// (`ns:item`, `xmlns:ns`), and what it holds, in order.
pub struct XmlElement {
    pub name: String,
    pub attributes: Map<String, String> = {},
    pub children: List<XmlNode> = [],
}

// What an element holds: an element, or text with its references
// replaced (a CDATA section is text too).
pub enum XmlNode {
    Element(XmlElement),
    Text(String),
}

// The root element of a document, with every element, attribute and text
// as written; comments, processing instructions and the `<?xml ...?>`
// line are left out. `Invalid`, with the line, for text that is not well
// formed, for a `<!DOCTYPE ...>` (its entities could read files or grow
// without end) and for elements nested more than 512 deep.
pub fn parse(text: String) -> Result<XmlElement, Error>
// The element as XML text, `&`, `<`, `>` and `"` escaped; an element
// without children is written `<name/>`.
pub fn build(root: XmlElement) -> String
// The root element read into `T`: a field is the attribute of its name,
// or else the child element of its name (every such child for a `List`,
// none an empty list unless the field has a default; any other missing
// field is its default or `None`); a field named `text`
// that is neither is the text of the element. Numbers, `Bool`, `Decimal`,
// dates and enums without data are read from text. `Invalid`, naming the
// field, when the text does not fit `T`.
pub fn decode<T>(text: String) -> Result<T, Error>
// The value as the element `root`: each field a child element of its
// name, the elements of a `List` one after the other, `None` left out, a
// field named `text` the text of the element.
pub fn encode<T>(value: T, root: String) -> String

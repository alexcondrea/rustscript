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

// Pictures as values: read from PNG, JPEG or GIF, changed by pure
// functions, written back as PNG, JPEG or GIF. Every function answers a new
// image and leaves the one it got as it was.

// `width` × `height` pixels, row after row from the top left, four bytes
// each: red, green, blue and alpha (0 is transparent, 255 opaque), alpha
// not multiplied into the colours.
pub struct Image {
    pub width: Int,
    pub height: Int,
    pub pixels: Bytes,
}

// One pixel, each part from 0 to 255.
pub struct Color {
    pub red: Int,
    pub green: Int,
    pub blue: Int,
    pub alpha: Int = 255,
}

pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
}

// The format the bytes start like, `None` for any other bytes; it reads
// only the first bytes, so it checks an upload before `decode`.
pub fn format_of(data: Bytes) -> ImageFormat?
// The first frame of a PNG, JPEG or GIF. Other bytes, broken ones, and a
// picture of more than `max_pixels` pixels (checked before its pixels are
// unpacked) are `Invalid`.
pub fn decode(data: Bytes, max_pixels: Int = 40000000) -> Result<Image, Error>
    requires max_pixels > 0 else "`max_pixels` is the largest picture to unpack, 1 or more"
// The image as PNG, JPEG (with `quality` from 1 to 100; alpha is left
// out) or GIF (256 colours at most). An image whose `pixels` do not hold
// `width * height * 4` bytes is `Invalid`.
pub fn encode(image: Image, format: ImageFormat = ImageFormat::Png, quality: Int = 90) -> Result<Bytes, Error>
    requires quality >= 1 && quality <= 100 else "`quality` runs from 1 (smallest) to 100 (best)"
// A `width` × `height` image of one colour, transparent by default.
pub fn new(width: Int, height: Int, fill: Color = Color { red: 0, green: 0, blue: 0, alpha: 0 }) -> Image
    requires width > 0 && height > 0 else "an image is at least 1 × 1 pixels"
// The pixel at column `x` and row `y`, counted from 0 at the top left.
pub fn pixel(image: Image, x: Int, y: Int) -> Color
    requires x >= 0 && x < image.width && y >= 0 && y < image.height else "`x` and `y` lie inside the image: 0 <= x < width, 0 <= y < height"
// The image with the pixel at `x`, `y` replaced by `color`.
pub fn set_pixel(image: Image, x: Int, y: Int, color: Color) -> Image
    requires x >= 0 && x < image.width && y >= 0 && y < image.height else "`x` and `y` lie inside the image: 0 <= x < width, 0 <= y < height"
// The `width` × `height` part whose top left pixel is at `x`, `y`.
pub fn crop(image: Image, x: Int, y: Int, width: Int, height: Int) -> Image
    requires width > 0 && height > 0 else "an image is at least 1 × 1 pixels"
    requires x >= 0 && y >= 0 && x + width <= image.width && y + height <= image.height else "the part lies inside the image"
// The image scaled to `width` × `height` (Catmull-Rom filter); keeping
// the proportions is up to the caller.
pub fn resize(image: Image, width: Int, height: Int) -> Image
    requires width > 0 && height > 0 else "an image is at least 1 × 1 pixels"
// `onto` with `image` drawn over it, its top left pixel at `x`, `y`,
// blended by its alpha; the parts outside `onto` are cut off.
pub fn draw(onto: Image, image: Image, x: Int, y: Int) -> Image

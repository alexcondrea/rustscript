# Images (`std/image`)

Pictures as values. `image::decode` reads the first frame of a PNG, JPEG or
GIF into an `Image`, whose `pixels` hold four bytes for each pixel (red,
green, blue, alpha), row after row from the top left. Every other function
is pure: it answers a new `Image` and leaves the one it got as it was, so
nothing here needs a `mock`. Reading and writing files is `Fs`.

```rust
use std/fs::{Fs}
use std/image::{Color, ImageFormat, Error, ErrorKind}

// A square thumbnail as JPEG, from an upload checked before it is read.
fn thumbnail(upload: Bytes, side: Int) -> Result<Bytes, Error> {
    if image::format_of(upload) == None {
        return Err(Error { message: "send a PNG, JPEG or GIF", kind: ErrorKind::Invalid })
    }
    let picture = image::decode(upload, 20000000)?
    let edge = picture.width.min(picture.height)
    let square = image::crop(picture, (picture.width - edge) / 2, (picture.height - edge) / 2, edge, edge)
    image::encode(image::resize(square, side, side), ImageFormat::Jpeg, 80)
}

fn main() -> Result<(), Error> !Fs {
    let red = Color { red: 255, green: 0, blue: 0 }
    let badge = image::set_pixel(image::new(16, 16, red), 0, 0, Color { red: 0, green: 0, blue: 0 })
    let framed = image::draw(image::new(20, 20), badge, 2, 2)
    Fs.write_bytes("badge.png", image::encode(framed)?)?
    let small = thumbnail(Fs.read_bytes("badge.png")?, 8)?
    println("${small.len() > 0}")
    Ok(())
}
```

- `image::format_of(data) -> ImageFormat?`: `Png`, `Jpeg` or `Gif` from the
  first bytes, `None` for anything else.
- `image::decode(data, max_pixels = 40000000) -> Result<Image, Error>`: the
  size is read from the header first, so a small file that claims a huge
  picture is `Invalid` before any pixel is unpacked. Other bytes and broken
  images are `Invalid` too.
- `image::encode(image, format = ImageFormat::Png, quality = 90) -> Result<Bytes, Error>`:
  `quality` (1 to 100) counts for JPEG, which also leaves alpha out; GIF has
  256 colours at most. `pixels` that do not hold `width * height * 4`
  bytes are `Invalid`.
- `image::new(width, height, fill = transparent)`, `image::pixel(image, x, y) -> Color`,
  `image::set_pixel(image, x, y, color)`, `image::crop(image, x, y, width, height)`,
  `image::resize(image, width, height)` (Catmull-Rom; keeping the
  proportions is up to the caller) and `image::draw(onto, image, x, y)`
  (blended by alpha, cut off at the edges). A pixel or part outside the
  image stops the program with the `requires` message of the function; a
  new or scaled image holds at most 40 million pixels.

//! `std/image`: pictures read from PNG, JPEG and GIF into `Image` values,
//! changed by pure functions and written back.

use rsc_conformance::run_source;

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/image::{{Image, Color, ImageFormat, Error}}\n\nfn run() -> Result<(), Error> {{\n{body}\n    Ok(())\n}}\n\nfn main() {{\n    match run() {{\n        Ok(_) => (),\n        Err(e) => println(\"error: ${{e.message}} ${{e.kind}}\"),\n    }}\n}}\n"
    ))
    .unwrap_or_else(|error| error.lines().next().unwrap_or_default().to_string())
}

#[test]
fn png_round_trip_keeps_every_pixel() {
    let output = printed(
        r#"    let red = Color { red: 255, green: 0, blue: 0 }
    let picture = image::set_pixel(image::new(3, 2), 2, 1, red)
    let data = image::encode(picture)?
    let back = image::decode(data)?
    let format = image::format_of(data)
    let corner = image::pixel(back, 2, 1)
    let empty = image::pixel(back, 0, 0)
    println("${back.width}x${back.height} ${format} ${corner.red},${corner.alpha} ${empty.alpha} ${back == picture}")"#,
    );

    assert_eq!(output, "3x2 Some(ImageFormat::Png) 255,255 0 true");
}

#[test]
fn jpeg_and_gif_are_written_and_read_back() {
    let output = printed(
        r#"    let blue = image::new(8, 8, Color { red: 0, green: 0, blue: 200 })
    let jpeg = image::decode(image::encode(blue, ImageFormat::Jpeg, 80)?)?
    let gif = image::decode(image::encode(blue, ImageFormat::Gif)?)?
    let j = image::pixel(jpeg, 4, 4)
    let g = image::pixel(gif, 4, 4)
    println("${j.blue > 190} ${j.red < 10} ${g.blue} ${g.alpha}")"#,
    );

    assert_eq!(output, "true true 200 255");
}

#[test]
fn crop_resize_and_draw_make_new_images() {
    let output = printed(
        r#"    let white = Color { red: 255, green: 255, blue: 255 }
    let black = Color { red: 0, green: 0, blue: 0 }
    let canvas = image::new(10, 10, white)
    let stamp = image::new(2, 2, black)
    let drawn = image::draw(canvas, stamp, 9, 9)
    let part = image::crop(drawn, 8, 8, 2, 2)
    let big = image::resize(part, 4, 6)
    let inside = image::pixel(drawn, 9, 9)
    let outside = image::pixel(drawn, 8, 8)
    println("${inside.red} ${outside.red} ${part.width}x${part.height} ${big.width}x${big.height} ${big.pixels.len()}")"#,
    );

    assert_eq!(output, "0 255 2x2 4x6 96");
}

#[test]
fn bytes_that_are_no_image_are_invalid() {
    let output = printed(
        r#"    let picture = image::decode(Bytes.from_utf8("hello"))?
    println("${picture.width}")"#,
    );

    assert_eq!(
        output,
        "error: the bytes are not a PNG, JPEG or GIF image ErrorKind::Invalid"
    );
}

#[test]
fn an_image_larger_than_max_pixels_is_refused_before_it_is_unpacked() {
    let output = printed(
        r#"    let data = image::encode(image::new(100, 100))?
    let picture = image::decode(data, 9999)?
    println("${picture.width}")"#,
    );

    assert_eq!(
        output,
        "error: the image is 100 × 100 = 10000 pixels, more than `max_pixels` (9999) ErrorKind::Invalid"
    );
}

#[test]
fn a_pixel_outside_the_image_stops_the_program() {
    let output = printed(
        r#"    let p = image::pixel(image::new(2, 2), 2, 0)
    println("${p.red}")"#,
    );

    assert_eq!(
        output,
        "`image::pixel` requires `x >= 0 && x < image.width && y >= 0 && y < image.height`: `x` and `y` lie inside the image: 0 <= x < width, 0 <= y < height"
    );
}

#[test]
fn pixels_that_do_not_fit_the_size_are_invalid() {
    let output = printed(
        r#"    let broken = Image { width: 2, height: 2, pixels: Bytes.from_utf8("abc") }
    let data = image::encode(broken)?
    println("${data.len()}")"#,
    );

    assert_eq!(
        output,
        "error: the `pixels` of a 2 × 2 image hold 16 bytes (4 for each pixel), found 3 ErrorKind::Invalid"
    );
}

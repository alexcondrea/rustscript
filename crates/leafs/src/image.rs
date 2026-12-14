//! `std/image`: PNG, JPEG and GIF read into an `Image` value (RGBA, one
//! byte per channel) and written back, with pure functions that read and
//! change pixels, cut, scale and draw one image onto another.

use std::io::Cursor;
use std::sync::Arc;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{ImageFormat, ImageReader, RgbaImage};
use rsc_vm::{
    CapabilityCallCtx, ERROR_KIND_INVALID, EnumData, EnumVal, HostCapabilityHandler, StructVal,
    Value,
};

use crate::{make_ok_result, std_error_result_of_kind};

/// The default of `max_pixels` in `decode`, and the most pixels `new` and
/// `resize` make: 40 million pixels are 160 MB of RGBA.
const MAX_PIXELS: u64 = 40_000_000;

pub fn make_image_handler() -> HostCapabilityHandler {
    Arc::new(handle_image)
}

fn handle_image(ctx: &CapabilityCallCtx<'_>, args: &[Value]) -> Result<Value, String> {
    let method = ctx.method;
    let int = |at: usize, name: &str| match args.get(at) {
        Some(Value::Int(n)) => Ok(*n),
        _ => Err(format!("`image::{method}` expects `{name}: Int`")),
    };
    let image = |at: usize| match args.get(at) {
        Some(value) => image_of(value),
        None => Err(format!("`image::{method}` expects an `Image`")),
    };
    match method {
        "format_of" => {
            let data = bytes_arg(args.first(), method)?;
            Ok(Value::Option(
                image::guess_format(data)
                    .ok()
                    .and_then(format_name)
                    .map(|name| Box::new(format_value(name))),
            ))
        }
        "decode" => {
            let data = bytes_arg(args.first(), method)?;
            let max_pixels = match args.get(1) {
                Some(Value::Int(n)) => u64::try_from(*n).unwrap_or(0),
                _ => MAX_PIXELS,
            };
            Ok(answer(
                decode(data, max_pixels).map(|img| image_value(&img)),
            ))
        }
        "encode" => {
            let format = match args.get(1) {
                None => "Png",
                Some(Value::Enum(e)) => e.variant.as_str(),
                Some(other) => return Err(format!("expected an `ImageFormat`, got {other}")),
            };
            let quality = match args.get(2) {
                Some(Value::Int(q @ 1..=100)) => *q as u8,
                None => 90,
                Some(other) => {
                    return Err(format!(
                        "`quality` runs from 1 (smallest) to 100 (best), found {other}"
                    ));
                }
            };
            let encoded = args
                .first()
                .ok_or_else(|| "`image::encode` expects an `Image`".to_string())
                .and_then(image_of)
                .and_then(|img| encode(&img, format, quality));
            Ok(match encoded {
                Ok(data) => make_ok_result(Value::Bytes(Arc::new(data))),
                Err(message) => std_error_result_of_kind(message, ERROR_KIND_INVALID),
            })
        }
        "new" => {
            let (width, height) = size(int(0, "width")?, int(1, "height")?)?;
            let fill = match args.get(2) {
                Some(value) => color_of(value)?,
                None => [0, 0, 0, 0],
            };
            Ok(image_value(&RgbaImage::from_pixel(
                width,
                height,
                image::Rgba(fill),
            )))
        }
        "pixel" => {
            let img = image(0)?;
            let (x, y) = inside(&img, int(1, "x")?, int(2, "y")?)?;
            Ok(color_value(img.get_pixel(x, y).0))
        }
        "set_pixel" => {
            let mut img = image(0)?;
            let (x, y) = inside(&img, int(1, "x")?, int(2, "y")?)?;
            let color = color_of(args.get(3).unwrap_or(&Value::Unit))?;
            img.put_pixel(x, y, image::Rgba(color));
            Ok(image_value(&img))
        }
        "crop" => {
            let img = image(0)?;
            let (x, y) = (int(1, "x")?, int(2, "y")?);
            let (width, height) = size(int(3, "width")?, int(4, "height")?)?;
            if x < 0
                || y < 0
                || x + i64::from(width) > i64::from(img.width())
                || y + i64::from(height) > i64::from(img.height())
            {
                return Err(format!(
                    "the part {width} × {height} at {x}, {y} does not lie inside the {} × {} image",
                    img.width(),
                    img.height()
                ));
            }
            let part = imageops::crop_imm(&img, x as u32, y as u32, width, height).to_image();
            Ok(image_value(&part))
        }
        "resize" => {
            let img = image(0)?;
            let (width, height) = size(int(1, "width")?, int(2, "height")?)?;
            Ok(image_value(&imageops::resize(
                &img,
                width,
                height,
                FilterType::CatmullRom,
            )))
        }
        "draw" => {
            let mut onto = image(0)?;
            let top = image(1)?;
            imageops::overlay(&mut onto, &top, int(2, "x")?, int(3, "y")?);
            Ok(image_value(&onto))
        }
        other => Err(format!("unknown function `image::{other}`")),
    }
}

fn bytes_arg<'a>(arg: Option<&'a Value>, method: &str) -> Result<&'a [u8], String> {
    match arg {
        Some(Value::Bytes(data)) => Ok(data.as_slice()),
        _ => Err(format!("`image::{method}` expects `Bytes`")),
    }
}

fn format_name(format: ImageFormat) -> Option<&'static str> {
    match format {
        ImageFormat::Png => Some("Png"),
        ImageFormat::Jpeg => Some("Jpeg"),
        ImageFormat::Gif => Some("Gif"),
        _ => None,
    }
}

fn format_value(name: &str) -> Value {
    Value::Enum(Arc::new(EnumVal {
        enum_name: "ImageFormat".to_string(),
        variant: name.to_string(),
        data: EnumData::Unit,
    }))
}

fn answer(outcome: Result<Value, String>) -> Value {
    match outcome {
        Ok(value) => make_ok_result(value),
        Err(message) => std_error_result_of_kind(message, ERROR_KIND_INVALID),
    }
}

/// The first frame, once the header shows a PNG, JPEG or GIF of at most
/// `max_pixels` pixels: the size is read before any pixel is unpacked.
fn decode(data: &[u8], max_pixels: u64) -> Result<RgbaImage, String> {
    let reader = || {
        ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .map_err(|e| e.to_string())
    };
    let first = reader()?;
    if first.format().and_then(format_name).is_none() {
        return Err("the bytes are not a PNG, JPEG or GIF image".to_string());
    }
    let (width, height) = first
        .into_dimensions()
        .map_err(|e| format!("the image cannot be read: {e}"))?;
    let pixels = u64::from(width) * u64::from(height);
    if pixels > max_pixels {
        return Err(format!(
            "the image is {width} × {height} = {pixels} pixels, more than `max_pixels` ({max_pixels})"
        ));
    }
    let decoded = reader()?
        .decode()
        .map_err(|e| format!("the image cannot be read: {e}"))?;
    Ok(decoded.to_rgba8())
}

fn encode(img: &RgbaImage, format: &str, quality: u8) -> Result<Vec<u8>, String> {
    let mut out = Cursor::new(Vec::new());
    let written = match format {
        "Png" => img.write_to(&mut out, ImageFormat::Png),
        "Gif" => img.write_to(&mut out, ImageFormat::Gif),
        "Jpeg" => {
            let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8();
            JpegEncoder::new_with_quality(&mut out, quality).encode_image(&rgb)
        }
        other => return Err(format!("`ImageFormat` has no variant `{other}`")),
    };
    written.map_err(|e| format!("the image cannot be written: {e}"))?;
    Ok(out.into_inner())
}

/// `width` and `height` of a new image: at least 1 each, at most
/// `MAX_PIXELS` together.
fn size(width: i64, height: i64) -> Result<(u32, u32), String> {
    if width < 1 || height < 1 {
        return Err(format!(
            "an image is at least 1 × 1 pixels, found {width} × {height}"
        ));
    }
    let pixels = (width as u128) * (height as u128);
    if pixels > u128::from(MAX_PIXELS) {
        return Err(format!(
            "an image holds at most {MAX_PIXELS} pixels, found {width} × {height}"
        ));
    }
    Ok((width as u32, height as u32))
}

fn inside(img: &RgbaImage, x: i64, y: i64) -> Result<(u32, u32), String> {
    if x < 0 || y < 0 || x >= i64::from(img.width()) || y >= i64::from(img.height()) {
        return Err(format!(
            "the pixel {x}, {y} lies outside the {} × {} image",
            img.width(),
            img.height()
        ));
    }
    Ok((x as u32, y as u32))
}

fn field<'a>(value: &'a StructVal, name: &str) -> Option<&'a Value> {
    value
        .fields
        .iter()
        .find(|(field, _)| field == name)
        .map(|(_, value)| value)
}

/// The pixels of an `Image` value, which must hold `width * height * 4`
/// bytes.
fn image_of(value: &Value) -> Result<RgbaImage, String> {
    let Value::Struct(img) = value else {
        return Err(format!("expected an `Image`, got {value}"));
    };
    let (Some(Value::Int(width)), Some(Value::Int(height)), Some(Value::Bytes(pixels))) = (
        field(img, "width"),
        field(img, "height"),
        field(img, "pixels"),
    ) else {
        return Err("expected an `Image { width, height, pixels }`".to_string());
    };
    let (w, h) = size(*width, *height)?;
    let expected = u64::from(w) * u64::from(h) * 4;
    if pixels.len() as u64 != expected {
        return Err(format!(
            "the `pixels` of a {width} × {height} image hold {expected} bytes (4 for each pixel), found {}",
            pixels.len()
        ));
    }
    RgbaImage::from_raw(w, h, pixels.as_ref().clone())
        .ok_or_else(|| "the `pixels` do not fit the size of the image".to_string())
}

fn image_value(img: &RgbaImage) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "Image".to_string(),
        fields: vec![
            ("width".to_string(), Value::Int(i64::from(img.width()))),
            ("height".to_string(), Value::Int(i64::from(img.height()))),
            (
                "pixels".to_string(),
                Value::Bytes(Arc::new(img.as_raw().clone())),
            ),
        ],
    }))
}

const CHANNELS: [&str; 4] = ["red", "green", "blue", "alpha"];

fn color_of(value: &Value) -> Result<[u8; 4], String> {
    let Value::Struct(color) = value else {
        return Err(format!("expected a `Color`, got {value}"));
    };
    let mut parts = [255u8; 4];
    for (part, name) in parts.iter_mut().zip(CHANNELS) {
        match field(color, name) {
            Some(Value::Int(n @ 0..=255)) => *part = *n as u8,
            Some(other) => {
                return Err(format!(
                    "the `{name}` of a `Color` runs from 0 to 255, found {other}"
                ));
            }
            None if name == "alpha" => {}
            None => return Err(format!("a `Color` has `{name}`")),
        }
    }
    Ok(parts)
}

fn color_value(parts: [u8; 4]) -> Value {
    Value::Struct(Arc::new(StructVal {
        name: "Color".to_string(),
        fields: CHANNELS
            .iter()
            .zip(parts)
            .map(|(name, part)| ((*name).to_string(), Value::Int(i64::from(part))))
            .collect(),
    }))
}

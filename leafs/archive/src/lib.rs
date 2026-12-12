//! The leaf `archive`: bytes compressed with gzip, zlib or deflate, and
//! files packed into zip and tar archives and read back, all on values in
//! memory.
//!
//! What is written does not depend on the clock: zip entries carry the
//! earliest time a zip can hold and tar entries time 0, so the same entries
//! give the same bytes.

// `export_leaf!` exports the C entry points `rsc` calls with raw pointers.
#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::io::{Cursor, Read, Write};

use flate2::Compression as Level;
use flate2::read::{DeflateDecoder, GzDecoder, ZlibDecoder};
use flate2::write::{DeflateEncoder, GzEncoder, ZlibEncoder};
use rsc_leaf_sdk::LeafError;
use rsc_leaf_sdk::serde_json::{Value, json};

/// The most bytes a call unpacks when it is not given a `limit`.
const DEFAULT_LIMIT: u64 = 1 << 30;

/// The level `compress` uses when it is not given one.
const DEFAULT_LEVEL: u32 = 6;

rsc_leaf_sdk::export_leaf! {
    functions: call,
}

/// One call of a function of the contract, its arguments as the JSON `rsc`
/// passes them: `Bytes` as a list of numbers, an enum as its variant's name,
/// a struct as an object.
pub fn call(name: &str, args: &[Value]) -> Result<Value, LeafError> {
    let data = || bytes_arg(args.first(), name);
    match name {
        "compress" => {
            let format = format_arg(args.get(1))?;
            let level = match args.get(2) {
                None | Some(Value::Null) => DEFAULT_LEVEL,
                Some(level) => match level.as_u64() {
                    Some(level @ 0..=9) => level as u32,
                    _ => {
                        return Err(LeafError::invalid(format!(
                            "the level runs from 0 (fastest) to 9 (smallest), found {level}"
                        )));
                    }
                },
            };
            Ok(json!(compress(&data()?, format, level)))
        }
        "decompress" => {
            let format = format_arg(args.get(1))?;
            let limit = limit_arg(args.get(2))?;
            invalid(decompress(&data()?, format, limit).map(|out| json!(out)))
        }
        "read_zip" => {
            let limit = limit_arg(args.get(1))?;
            invalid(read_zip(&data()?, limit).map(entry_list))
        }
        "write_zip" => invalid(write_zip(&entries_of(args.first())?).map(|out| json!(out))),
        "read_tar" => invalid(read_tar(&data()?).map(entry_list)),
        "write_tar" => invalid(write_tar(&entries_of(args.first())?).map(|out| json!(out))),
        other => Err(rsc_leaf_sdk::unknown_function(other).into()),
    }
}

fn invalid(outcome: Result<Value, String>) -> Result<Value, LeafError> {
    outcome.map_err(LeafError::invalid)
}

/// `Bytes` as `rsc` passes them: a list of the byte values.
fn bytes_of(value: &Value) -> Option<Vec<u8>> {
    value
        .as_array()?
        .iter()
        .map(|byte| byte.as_u64().and_then(|byte| u8::try_from(byte).ok()))
        .collect()
}

fn bytes_arg(arg: Option<&Value>, name: &str) -> Result<Vec<u8>, LeafError> {
    arg.and_then(bytes_of)
        .ok_or_else(|| format!("`archive::{name}` expects `Bytes`").into())
}

fn format_arg(arg: Option<&Value>) -> Result<Format, LeafError> {
    match arg {
        None | Some(Value::Null) => Ok(Format::Gzip),
        Some(Value::String(variant)) => match variant.as_str() {
            "Gzip" => Ok(Format::Gzip),
            "Zlib" => Ok(Format::Zlib),
            "Deflate" => Ok(Format::Deflate),
            other => Err(format!("`Compression` has no variant `{other}`").into()),
        },
        Some(other) => Err(format!("expected a `Compression`, got {other}").into()),
    }
}

fn limit_arg(arg: Option<&Value>) -> Result<u64, LeafError> {
    match arg {
        None | Some(Value::Null) => Ok(DEFAULT_LIMIT),
        Some(limit) => limit.as_u64().ok_or_else(|| {
            LeafError::invalid(format!(
                "`limit` is the most bytes to unpack, 0 or more, found {limit}"
            ))
        }),
    }
}

fn entries_of(arg: Option<&Value>) -> Result<Vec<Entry>, LeafError> {
    let Some(items) = arg.and_then(Value::as_array) else {
        return Err("expected `List<Entry>`".into());
    };
    items
        .iter()
        .map(|item| {
            match (
                item.get("name").and_then(Value::as_str),
                item.get("data").and_then(bytes_of),
            ) {
                (Some(name), Some(data)) => Ok(Entry {
                    name: name.to_string(),
                    data,
                }),
                _ => Err("an `Entry` has `name: String` and `data: Bytes`".into()),
            }
        })
        .collect()
}

fn entry_list(entries: Vec<Entry>) -> Value {
    Value::Array(
        entries
            .into_iter()
            .map(|entry| json!({ "name": entry.name, "data": entry.data }))
            .collect(),
    )
}

#[derive(Clone, Copy)]
enum Format {
    Gzip,
    Zlib,
    Deflate,
}

fn compress(data: &[u8], format: Format, level: u32) -> Vec<u8> {
    let level = Level::new(level);
    let written = match format {
        Format::Gzip => {
            let mut encoder = GzEncoder::new(Vec::new(), level);
            encoder.write_all(data).and_then(|()| encoder.finish())
        }
        Format::Zlib => {
            let mut encoder = ZlibEncoder::new(Vec::new(), level);
            encoder.write_all(data).and_then(|()| encoder.finish())
        }
        Format::Deflate => {
            let mut encoder = DeflateEncoder::new(Vec::new(), level);
            encoder.write_all(data).and_then(|()| encoder.finish())
        }
    };
    written.expect("compressing into memory cannot fail")
}

fn decompress(data: &[u8], format: Format, limit: u64) -> Result<Vec<u8>, String> {
    let (name, reader): (&str, Box<dyn Read + '_>) = match format {
        Format::Gzip => ("gzip", Box::new(GzDecoder::new(data))),
        Format::Zlib => ("zlib", Box::new(ZlibDecoder::new(data))),
        Format::Deflate => ("deflate", Box::new(DeflateDecoder::new(data))),
    };
    read_limited(reader, limit, || {
        format!("the bytes unpack to more than {limit} bytes")
    })
    .map_err(|e| e.unwrap_or_else(|| format!("the bytes are not {name} data")))
}

/// Everything `reader` gives, up to `limit` bytes: `Err(Some(..))` past the
/// limit, `Err(None)` when the reader fails.
fn read_limited(
    reader: impl Read,
    limit: u64,
    too_large: impl FnOnce() -> String,
) -> Result<Vec<u8>, Option<String>> {
    let mut out = Vec::new();
    reader
        .take(limit.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|_| None)?;
    if out.len() as u64 > limit {
        return Err(Some(too_large()));
    }
    Ok(out)
}

/// `Err` when an archive's entry name would leave the folder it is
/// unpacked into, or is no name at all.
fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.ends_with('/') {
        return Err(format!("`{name}` is no file name for an archive entry"));
    }
    if name.starts_with('/') || name.contains('\\') || name.split('/').any(|part| part == "..") {
        return Err(format!(
            "the entry `{name}` is absolute or climbs out with `..`; an entry's name is a relative path with `/` between its parts"
        ));
    }
    Ok(())
}

struct Entry {
    name: String,
    data: Vec<u8>,
}

fn read_zip(data: &[u8], limit: u64) -> Result<Vec<Entry>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(data))
        .map_err(|e| format!("the bytes are not a zip archive: {e}"))?;
    let mut entries = Vec::new();
    let mut left = limit;
    for index in 0..archive.len() {
        let file = archive
            .by_index(index)
            .map_err(|e| format!("entry {index} of the zip archive cannot be read: {e}"))?;
        if file.is_dir() {
            continue;
        }
        let name = file.name().to_string();
        check_name(&name)?;
        let data = read_limited(file, left, || {
            format!("the files of the zip archive are more than {limit} bytes together")
        })
        .map_err(|e| {
            e.unwrap_or_else(|| format!("the entry `{name}` of the zip archive is damaged"))
        })?;
        left -= data.len() as u64;
        entries.push(Entry { name, data });
    }
    Ok(entries)
}

fn write_zip(entries: &[Entry]) -> Result<Vec<u8>, String> {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644)
        .large_file(
            entries
                .iter()
                .any(|entry| entry.data.len() as u64 >= u32::MAX as u64),
        );
    for entry in entries {
        check_name(&entry.name)?;
        writer
            .start_file(entry.name.as_str(), options)
            .map_err(|e| format!("the entry `{}` cannot be written: {e}", entry.name))?;
        writer
            .write_all(&entry.data)
            .map_err(|e| format!("the entry `{}` cannot be written: {e}", entry.name))?;
    }
    let written = writer
        .finish()
        .map_err(|e| format!("the zip archive cannot be finished: {e}"))?;
    Ok(written.into_inner())
}

fn read_tar(data: &[u8]) -> Result<Vec<Entry>, String> {
    let mut archive = tar::Archive::new(data);
    let mut entries = Vec::new();
    let damaged = |e: std::io::Error| format!("the bytes are not a tar archive: {e}");
    for entry in archive.entries().map_err(damaged)? {
        let mut entry = entry.map_err(damaged)?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let name = entry
            .path()
            .map_err(damaged)?
            .to_string_lossy()
            .into_owned();
        check_name(&name)?;
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|e| format!("the entry `{name}` of the tar archive is damaged: {e}"))?;
        entries.push(Entry { name, data });
    }
    Ok(entries)
}

fn write_tar(entries: &[Entry]) -> Result<Vec<u8>, String> {
    let mut builder = tar::Builder::new(Vec::new());
    for entry in entries {
        check_name(&entry.name)?;
        let mut header = tar::Header::new_gnu();
        header.set_size(entry.data.len() as u64);
        header.set_mode(0o644);
        header.set_mtime(0);
        header.set_entry_type(tar::EntryType::Regular);
        builder
            .append_data(&mut header, entry.name.as_str(), entry.data.as_slice())
            .map_err(|e| format!("the entry `{}` cannot be written: {e}", entry.name))?;
    }
    builder
        .into_inner()
        .map_err(|e| format!("the tar archive cannot be finished: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, data: &str) -> Entry {
        Entry {
            name: name.to_string(),
            data: data.as_bytes().to_vec(),
        }
    }

    #[test]
    fn the_same_entries_give_the_same_zip_and_tar() {
        let entries = [entry("a.txt", "alpha"), entry("dir/b.txt", "bravo")];

        assert_eq!(
            (write_zip(&entries), write_tar(&entries)),
            (write_zip(&entries), write_tar(&entries))
        );
    }

    #[test]
    fn a_name_that_climbs_out_is_refused() {
        assert!(write_tar(&[entry("../evil", "x")]).is_err());
    }

    #[test]
    fn unpacking_past_the_limit_is_an_error() {
        let packed = compress(&[0; 1000], Format::Gzip, 9);

        assert!(decompress(&packed, Format::Gzip, 999).is_err());
    }
}

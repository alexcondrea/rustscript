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

// How `compress` packs bytes: gzip (`.gz`, RFC 1952), zlib (RFC 1950) or
// raw deflate (RFC 1951).
pub enum Compression {
    Gzip,
    Zlib,
    Deflate,
}

// A file in a zip or tar archive: its path inside the archive, parts
// joined with `/`, and its bytes.
pub struct Entry {
    pub name: String,
    pub data: Bytes,
}

// `level` runs from 0 (stored, fastest) to 9 (smallest).
pub fn compress(data: Bytes, format: Compression = Compression::Gzip, level: Int = 6) -> Bytes
    requires level >= 0 && level <= 9 else "the level runs from 0 (fastest) to 9 (smallest)"
// `Invalid` for bytes `format` did not write, or when they unpack to more
// than `limit` bytes.
pub fn decompress(data: Bytes, format: Compression = Compression::Gzip, limit: Int = 1073741824) -> Result<Bytes, Error>
    requires limit >= 0 else "`limit` is the most bytes to unpack, 0 or more"
// The files of a zip archive, in its order; folders are left out.
// `Invalid` for bytes that are no zip archive, an entry whose name is
// absolute or climbs out with `..`, or files of more than `limit` bytes
// together.
pub fn read_zip(data: Bytes, limit: Int = 1073741824) -> Result<List<Entry>, Error>
    requires limit >= 0 else "`limit` is the most bytes to unpack, 0 or more"
// A zip archive of the entries, each compressed with deflate, all with
// the same time (1980-01-01), so the same entries give the same bytes.
pub fn write_zip(entries: List<Entry>) -> Result<Bytes, Error>
// The files of a tar archive (a `.tar.gz` is `read_tar(decompress(data)?)`),
// in its order; folders and links are left out.
pub fn read_tar(data: Bytes) -> Result<List<Entry>, Error>
// A tar archive of the entries, each with mode 644 and time 0, so the
// same entries give the same bytes.
pub fn write_tar(entries: List<Entry>) -> Result<Bytes, Error>

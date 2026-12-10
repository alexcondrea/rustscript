pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
}

// What `Fs.metadata` tells about a file or a folder.
pub struct FileInfo {
    // The length in bytes; 0 for a folder.
    pub size: Int,
    pub modified: DateTime,
    pub is_dir: Bool,
}

pub capability Fs {
    fn read_text(path: String) -> Result<String, Error>
    fn read_bytes(path: String) -> Result<Bytes, Error>
    // Replaces the file, or adds to its end when `append` is `true`; a
    // missing file is created either way.
    fn write_text(path: String, content: String, append: Bool = false) -> Result<(), Error>
    fn write_bytes(path: String, data: Bytes, append: Bool = false) -> Result<(), Error>
    fn exists(path: String) -> Bool
    fn metadata(path: String) -> Result<FileInfo, Error>
    // The names in a folder, sorted.
    fn list_dir(path: String) -> Result<List<String>, Error>
    // Every file and folder below a folder, as paths relative to it joined
    // with `/`, sorted.
    fn walk(path: String) -> Result<List<String>, Error>
    fn create_dir_all(path: String) -> Result<(), Error>
    // A file, or a folder with all it holds.
    fn remove(path: String) -> Result<(), Error>
    // Moves a file or a folder; a file at `to` is replaced.
    fn rename(from: String, to: String) -> Result<(), Error>
    // Copies a file; a file at `to` is replaced.
    fn copy(from: String, to: String) -> Result<(), Error>
    // The folder of the system for temporary files.
    fn temp_dir() -> String
    // A new, empty folder inside `temp_dir()` with a name no other has,
    // which only the user running the program may open.
    fn create_temp_dir() -> Result<String, Error>
    // A new, empty file inside `temp_dir()` with a name no other has,
    // which only the user running the program may read.
    fn create_temp_file() -> Result<String, Error>
}

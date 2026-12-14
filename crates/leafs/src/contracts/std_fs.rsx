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

// What `Fs.metadata` tells about a file or a folder.
pub struct FileInfo {
    // The length in bytes; 0 for a folder.
    pub size: Int,
    pub modified: DateTime,
    pub is_dir: Bool,
    // The permission bits, as `chmod` reads them in octal: octal `644` is
    // `Int.parse("644", 8)`, 420; `mode.to_base(8)` shows them.
    pub mode: Int = 0,
}

pub capability Fs {
    fn read_text(path: String) -> Result<String, Error>
    fn read_bytes(path: String) -> Result<Bytes, Error>
    // Replaces the file, or adds to its end when `append` is `true`; a
    // missing file is created either way.
    fn write_text(path: String, content: String, append: Bool = false) -> Result<(), Error>
    fn write_bytes(path: String, data: Bytes, append: Bool = false) -> Result<(), Error>
    fn exists(path: String) -> Bool
    // What a path is; a link answers for what it points to.
    fn metadata(path: String) -> Result<FileInfo, Error>
    // Sets the permission bits of a file or a folder, as `chmod` does.
    fn set_mode(path: String, mode: Int) -> Result<(), Error>
        requires mode >= 0 && mode <= 4095 else "a mode is permission bits from 0 to 4095 (octal 7777)"
    // Makes `path` a symbolic link to `target`, which need not exist; a
    // relative `target` is read from the folder of `path`.
    fn link(target: String, path: String) -> Result<(), Error>
    // The target a symbolic link points to, as it was written; a path
    // that is not a link is `Invalid`.
    fn read_link(path: String) -> Result<String, Error>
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
    // A file of the folder given to `rsc dev --static <dir>`, or bundled
    // into the executable by `rsc build --static <dir>`, by its path inside
    // that folder (`"emails/welcome.html"`). A path that leaves the folder
    // is `Invalid`; a missing file, or a program run without such a folder,
    // `NotFound`.
    fn read_static(path: String) -> Result<Bytes, Error>
}

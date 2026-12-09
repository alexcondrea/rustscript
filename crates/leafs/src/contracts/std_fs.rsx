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

pub capability Fs {
    fn read_text(path: String) -> Result<String, Error>
    fn read_bytes(path: String) -> Result<Bytes, Error>
    fn write_text(path: String, content: String) -> Result<(), Error>
    fn write_bytes(path: String, data: Bytes) -> Result<(), Error>
    fn exists(path: String) -> Bool
    fn list_dir(path: String) -> Result<List<String>, Error>
    fn create_dir_all(path: String) -> Result<(), Error>
    fn remove(path: String) -> Result<(), Error>
    fn temp_dir() -> String
}

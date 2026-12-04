pub capability Log {
    fn info(message: String, fields: Map<String, String> = {})
    fn warn(message: String, fields: Map<String, String> = {})
    fn error(message: String, fields: Map<String, String> = {})
    fn debug(message: String, fields: Map<String, String> = {})
}

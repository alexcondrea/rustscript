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

// The arguments of a program taken apart by `env::parse_args`.
pub struct Args {
    // `--name=value` as `"name": "value"`, `--name` as `"name": "true"`.
    pub flags: Map<String, String>,
    // Every other argument, in order, and all of them after `--`.
    pub positional: List<String>,
}

// The flags and the other arguments of `args`, usually `Env.args()`. A
// flag is `--name=value` or `--name`; there is no `--name value`, which
// could not be told from a flag followed by an argument. `-`, negative
// numbers and everything after `--` are positional. A flag given twice,
// `--` followed by `=` or `-`, and a short flag such as `-v` are `Invalid`.
pub fn parse_args(args: List<String>) -> Result<Args, Error>

// A user of the system, as `Env.lookup_user` finds it.
pub struct UserInfo {
    // The login name.
    pub name: String,
    pub id: Int,
    // The id of the user's own group.
    pub group_id: Int,
    // The full name, empty when the system has none.
    pub full_name: String,
    pub home_dir: String,
}

// A group of the system, as `Env.lookup_group` finds it.
pub struct GroupInfo {
    pub name: String,
    pub id: Int,
}

pub capability Env {
    fn get(key: String) -> String?
    fn require(key: String) -> Result<String, Error>
    fn args() -> List<String>
    fn cwd() -> Result<String, Error>
    // The home folder of the user running the program (`$HOME`, else the
    // user database); `NotFound` when there is none.
    fn home_dir() -> Result<String, Error>
    // The login name of the user running the program; `NotFound` when the
    // system knows none.
    fn user_name() -> Result<String, Error>
    // The numeric ids of the user and the group running the program, as
    // file owners and `id -u`/`id -g` give them; `NotFound` on a system
    // without them (Windows).
    fn user_id() -> Result<Int, Error>
    fn group_id() -> Result<Int, Error>
    // The ids of every group the user running the program belongs to, its
    // own group first, as `id -G` gives them.
    fn group_ids() -> Result<List<Int>, Error>
    // A user or a group of the system by its name or its id;
    // `Env.lookup_user_by_id(Env.user_id()?)` is the one running the
    // program. One the system does not know is `NotFound`, and so is every
    // one on a system without users and groups (Windows).
    fn lookup_user(name: String) -> Result<UserInfo, Error>
    fn lookup_user_by_id(id: Int) -> Result<UserInfo, Error>
    fn lookup_group(name: String) -> Result<GroupInfo, Error>
    fn lookup_group_by_id(id: Int) -> Result<GroupInfo, Error>
    // The name of the machine, as the system reports it.
    fn hostname() -> Result<String, Error>
    // The next line of the standard input, without its `\n` or `\r\n`, for
    // a program that asks and waits for an answer; `None` once the input
    // has ended.
    fn read_line() -> String?
    // The rest of the standard input, whole, for a program that reads its
    // input piped in: `Env.read_input()?.lines()`.
    fn read_input() -> Result<String, Error>
    // Ends the program at once with `status` (0 success, else failure)
    // for the shell or the program that started it; nothing after the call
    // runs. A program that just ends, or whose `main` returns `Err`, ends
    // with 0 or 1 without it.
    fn exit(status: Int)
        requires status >= 0 && status <= 255 else "an exit status runs from 0 to 255"
}

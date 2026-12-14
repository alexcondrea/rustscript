//! The user and group database of the system, read for `Env`.

/// A user as the user database has it.
pub(super) struct UserEntry {
    pub name: String,
    pub id: i64,
    pub group_id: i64,
    pub full_name: String,
    pub home_dir: String,
}

/// A group as the group database has it.
pub(super) struct GroupEntry {
    pub name: String,
    pub id: i64,
}

/// What a user or a group is looked up by.
pub(super) enum Key<'a> {
    Name(&'a str),
    Id(i64),
}

/// The user of `key`; `Ok(None)` when there is none (always off Unix).
pub(super) fn user(key: Key<'_>) -> Result<Option<UserEntry>, String> {
    #[cfg(unix)]
    {
        unix::user(key)
    }
    #[cfg(not(unix))]
    {
        let _ = key;
        Ok(None)
    }
}

/// The group of `key`; `Ok(None)` when there is none (always off Unix).
pub(super) fn group(key: Key<'_>) -> Result<Option<GroupEntry>, String> {
    #[cfg(unix)]
    {
        unix::group(key)
    }
    #[cfg(not(unix))]
    {
        let _ = key;
        Ok(None)
    }
}

/// The ids of every group the effective user belongs to, its own group
/// first; `Ok(None)` when the user database knows no such user.
pub(super) fn group_ids() -> Result<Option<Vec<i64>>, String> {
    #[cfg(unix)]
    {
        unix::group_ids()
    }
    #[cfg(not(unix))]
    {
        Ok(None)
    }
}

#[cfg(unix)]
mod unix {
    use std::ffi::{CStr, CString};

    use libc::{c_char, c_int};

    use super::{GroupEntry, Key, UserEntry};

    pub(super) fn user(key: Key<'_>) -> Result<Option<UserEntry>, String> {
        match key {
            Key::Name(name) => {
                let Ok(name) = CString::new(name) else {
                    return Ok(None);
                };
                // SAFETY: every pointer is valid for the call; `size` is the
                // length of `buffer`.
                read_entry(
                    |entry: &mut libc::passwd, buffer, size, found| unsafe {
                        libc::getpwnam_r(name.as_ptr(), entry, buffer, size, found)
                    },
                    user_entry,
                )
            }
            Key::Id(id) => {
                let Ok(id) = libc::uid_t::try_from(id) else {
                    return Ok(None);
                };
                // SAFETY: as above.
                read_entry(
                    |entry: &mut libc::passwd, buffer, size, found| unsafe {
                        libc::getpwuid_r(id, entry, buffer, size, found)
                    },
                    user_entry,
                )
            }
        }
    }

    pub(super) fn group(key: Key<'_>) -> Result<Option<GroupEntry>, String> {
        match key {
            Key::Name(name) => {
                let Ok(name) = CString::new(name) else {
                    return Ok(None);
                };
                // SAFETY: every pointer is valid for the call; `size` is the
                // length of `buffer`.
                read_entry(
                    |entry: &mut libc::group, buffer, size, found| unsafe {
                        libc::getgrnam_r(name.as_ptr(), entry, buffer, size, found)
                    },
                    group_entry,
                )
            }
            Key::Id(id) => {
                let Ok(id) = libc::gid_t::try_from(id) else {
                    return Ok(None);
                };
                // SAFETY: as above.
                read_entry(
                    |entry: &mut libc::group, buffer, size, found| unsafe {
                        libc::getgrgid_r(id, entry, buffer, size, found)
                    },
                    group_entry,
                )
            }
        }
    }

    pub(super) fn group_ids() -> Result<Option<Vec<i64>>, String> {
        // SAFETY: `geteuid` takes nothing and cannot fail.
        let euid = unsafe { libc::geteuid() };
        let Some(me) = user(Key::Id(i64::from(euid)))? else {
            return Ok(None);
        };
        let Ok(name) = CString::new(me.name) else {
            return Ok(None);
        };
        let mut groups: Vec<libc::gid_t> = vec![0; 64];
        loop {
            let mut count = c_int::try_from(groups.len()).unwrap_or(c_int::MAX);
            // SAFETY: `groups` holds `count` ids of the size the call writes
            // (`gid_t` and `c_int` are both 32 bits wide).
            let status = unsafe {
                libc::getgrouplist(
                    name.as_ptr(),
                    me.group_id as _,
                    groups.as_mut_ptr().cast(),
                    &mut count,
                )
            };
            if status < 0 {
                if groups.len() >= 1 << 16 {
                    return Err("the user belongs to too many groups to list".into());
                }
                let wanted = usize::try_from(count).unwrap_or(0);
                groups.resize(wanted.max(groups.len() * 2), 0);
                continue;
            }
            groups.truncate(usize::try_from(count).unwrap_or(0));
            let mut ids: Vec<i64> = Vec::with_capacity(groups.len());
            for id in groups {
                let id = i64::from(id);
                if !ids.contains(&id) {
                    ids.push(id);
                }
            }
            return Ok(Some(ids));
        }
    }

    fn user_entry(entry: &libc::passwd) -> UserEntry {
        let gecos = text(entry.pw_gecos);
        UserEntry {
            name: text(entry.pw_name),
            id: i64::from(entry.pw_uid),
            group_id: i64::from(entry.pw_gid),
            full_name: gecos.split(',').next().unwrap_or_default().to_string(),
            home_dir: text(entry.pw_dir),
        }
    }

    fn group_entry(entry: &libc::group) -> GroupEntry {
        GroupEntry {
            name: text(entry.gr_name),
            id: i64::from(entry.gr_gid),
        }
    }

    fn text(ptr: *const c_char) -> String {
        if ptr.is_null() {
            return String::new();
        }
        // SAFETY: a non-null string of an entry the call filled in points
        // into its buffer, which is still alive.
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }

    /// Calls a reentrant lookup (`getpwnam_r` and the like) with a buffer
    /// that grows while it is too small; `Ok(None)` when there is no entry.
    fn read_entry<E: Copy, T>(
        mut call: impl FnMut(&mut E, *mut c_char, usize, *mut *mut E) -> c_int,
        convert: impl Fn(&E) -> T,
    ) -> Result<Option<T>, String> {
        let mut buffer = vec![0 as c_char; 4096];
        loop {
            // SAFETY: `E` is `libc::passwd` or `libc::group`, plain C
            // structs for which all zero bytes are a valid value.
            let mut entry: E = unsafe { std::mem::zeroed() };
            let mut found: *mut E = std::ptr::null_mut();
            let status = call(&mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found);
            if status == libc::ERANGE && buffer.len() < 1 << 20 {
                buffer.resize(buffer.len() * 2, 0);
                continue;
            }
            if status == 0 && !found.is_null() {
                return Ok(Some(convert(&entry)));
            }
            if status == 0 || status == libc::ENOENT || status == libc::ESRCH {
                return Ok(None);
            }
            return Err(std::io::Error::from_raw_os_error(status).to_string());
        }
    }
}

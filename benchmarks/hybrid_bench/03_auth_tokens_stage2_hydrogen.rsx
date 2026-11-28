use std/sql::{Sql}
use std/env::{Env}
use std/clock::{Clock}
use std/crypto::{Crypto, Error}

pub struct UserRow { pub id: Int, pub email: String, pub active: Bool = true }

pub enum AuthResult {
    Authenticated { user: UserRow, signature: String },
    Expired,
    MissingSecret,
    Unauthorized
}

pub fn verify_session(user_id: Int, expires_unix: Int) -> Result<AuthResult, Error> !Sql, Env, Clock {
    let Some(secret) = Env.get("SESSION_SECRET") else {
        return Ok(AuthResult::MissingSecret)
    }
    let now = Clock.now().unix()
    if now > expires_unix {
        return Ok(AuthResult::Expired)
    }
    let Some(row) = Sql.query_optional<UserRow>("SELECT id, email, active FROM users WHERE id = ?", [user_id])? else {
        return Ok(AuthResult::Unauthorized)
    }
    if !row.active {
        return Ok(AuthResult::Unauthorized)
    }
    let sig = Crypto.hmac_sha256(secret, "${row.id}:${expires_unix}")
    Ok(AuthResult::Authenticated { user: row, signature: sig })
}

test "MissingSecret" {
    mock Env {
        get(_k) => None
    } in {
        mock Clock {
            now() => DateTime.parse("2026-11-28T12:00:00Z") ?? DateTime.from_unix(0),
            unix_ms() => 0
        } in {
            mock Sql {
                query_optional(_sql, _params) => Ok(None)
            } in {
                assert_eq(verify_session(1, 1000), Ok(AuthResult::MissingSecret))
            }
        }
    }
}

test "Expired" {
    mock Env {
        get(_k) => Some("secret")
    } in {
        mock Clock {
            now() => DateTime.parse("2026-11-28T12:00:00Z") ?? DateTime.from_unix(0),
            unix_ms() => 999
        } in {
            mock Sql {
                query_optional(_sql, _params) => Ok(Some(UserRow { id: 1, email: "a@b.com", active: true }))
            } in {
                assert_eq(verify_session(1, 1000), Ok(AuthResult::Expired))
            }
        }
    }
}

test "Unauthorized" {
    mock Env {
        get(_k) => Some("secret")
    } in {
        mock Clock {
            now() => DateTime.parse("1970-01-01T00:00:00Z") ?? DateTime.from_unix(0),
            unix_ms() => 0
        } in {
            mock Sql {
                query_optional(_sql, _params) => Ok(Some(UserRow { id: 1, email: "a@b.com", active: false }))
            } in {
                assert_eq(verify_session(1, 2000), Ok(AuthResult::Unauthorized))
            }
        }
    }
}

test "Authenticated" {
    mock Env {
        get(_k) => Some("secret")
    } in {
        mock Clock {
            now() => DateTime.parse("1970-01-01T00:00:00Z") ?? DateTime.from_unix(0),
            unix_ms() => 0
        } in {
            mock Sql {
                query_optional(_sql, _params) => Ok(Some(UserRow { id: 1, email: "a@b.com", active: true }))
            } in {
                let sig = Crypto.hmac_sha256("secret", "1:3000")
                assert_eq(verify_session(1, 3000), Ok(AuthResult::Authenticated { user: UserRow { id: 1, email: "a@b.com", active: true }, signature: sig }))
            }
        }
    }
}

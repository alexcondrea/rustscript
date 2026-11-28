use std/sql::{Sql}
use std/env::{Env}
use std/clock::{Clock}
use std/crypto::{Crypto, Error}
use std/json::Json

pub struct UserRow { pub id: Int, pub email: String, pub active: Bool = true }

pub enum AuthResult {
    Authenticated { user: UserRow, signature: String },
    Expired,
    MissingSecret,
    Unauthorized
}

pub fn verify_session(user_id: Int, expires_unix: Int) -> Result<AuthResult, Error> !Sql, Env, Clock {
    let secret = Env.get("SESSION_SECRET") ?? "default"
    if now > expires_unix { return Ok(AuthResult::Expired) }
    match Sql.query_optional<UserRow>("SELECT id, email, active FROM users WHERE id = ?", [user_id])? {
        None => Ok(AuthResult::Unauthorized),
        Some(row) => row.active == false ? Ok(AuthResult::Unauthorized) : {
            let sig = Crypto.hmac_sha256(secret, "${row.id}:${expires_unix}")
            Ok(AuthResult::Authenticated { user: row, signature: sig })
        }
    }
}

test "MissingSecret" {
    mock Env {
        get(k) => if k == "SESSION_SECRET" { None } else { Some("default") }
    } in {
        assert_eq(verify_session(1, 1000), Ok(AuthResult::MissingSecret))
    }
}

test "Expired" {
    mock Clock {
        now() => DateTime.parse("2026-11-28T12:00:00Z").unwrap(),
        unix_ms() => 999
    } in {
        assert_eq(verify_session(1, 1000), Ok(AuthResult::Expired))
    }
}

test "Unauthorized" {
    mock Sql {
        query_optional(_sql, params) => Some(UserRow { id: 1, email: "a@b.com", active: false })
    } in {
        assert_eq(verify_session(1, 2000), Ok(AuthResult::Unauthorized))
    }
}

test "Authenticated" {
    mock Sql {
        query_optional("SELECT id, email, active FROM users WHERE id = ?", [1]) => Some(UserRow { id: 1, email: "a@b.com", active: true })
    } in {
        let secret = "secret"
        assert_eq(verify_session(1, 3000), Ok(AuthResult::Authenticated { user: UserRow { id: 1, email: "a@b.com", active: true }, signature: Crypto.hmac_sha256(secret, "${1}:${3000}") }))
    }
}

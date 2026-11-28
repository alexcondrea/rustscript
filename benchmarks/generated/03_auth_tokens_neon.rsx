use std/sql::{Sql}
use std/env::{Env}
use std/clock::{Clock}
use std/crypto::{Crypto}
use std/http::{Error}

pub struct UserRow {
    pub id: Int,
    pub email: String,
    pub active: Bool = true,
}

pub enum AuthResult {
    Authenticated { user: UserRow, signature: String },
    Expired,
    MissingSecret,
    Unauthorized,
}

pub fn verify_session(user_id: Int, expires_unix: Int) -> Result<AuthResult, Error> !Sql, Env, Clock {
    let Some(secret) = Env.get("SESSION_SECRET") else {
        return Ok(AuthResult::MissingSecret)
    }

    let now = Clock.now().unix()
    if now > expires_unix {
        return Ok(AuthResult::Expired)
    }

    let Some(user) = Sql.query_optional<UserRow>("SELECT id, email, active FROM users WHERE id = ?", [user_id])? else {
        return Ok(AuthResult::Unauthorized)
    }

    if !user.active {
        return Ok(AuthResult::Unauthorized)
    }

    let sig = Crypto.hmac_sha256(secret, "${user.id}:${expires_unix}")
    Ok(AuthResult::Authenticated { user: user, signature: sig })
}

test "verify_session returns MissingSecret when SESSION_SECRET is unset" {
    mock Env {
        get(_k) => { None }
    } in {
        mock Clock {
            now() => { DateTime.from_unix(1000) }
        } in {
            mock Sql {
                query_optional(_sql, _params) => { Ok(None) }
            } in {
                match verify_session(1, 2000)? {
                    AuthResult::MissingSecret => { assert_eq(true, true) }
                    _ => { assert_eq("unexpected", "MissingSecret") }
                }
            }
        }
    }
}

test "verify_session returns Expired when clock is past expires_unix" {
    mock Env {
        get(k) => { if k == "SESSION_SECRET" { Some("test-secret") } else { None } }
    } in {
        mock Clock {
            now() => { DateTime.from_unix(1500) }
        } in {
            mock Sql {
                query_optional(_sql, _params) => {
                    Ok(Some(UserRow { id: 1, email: "alice@example.com" }))
                }
            } in {
                match verify_session(1, 1000)? {
                    AuthResult::Expired => { assert_eq(true, true) }
                    _ => { assert_eq("unexpected", "Expired") }
                }
            }
        }
    }
}

test "verify_session returns Unauthorized for missing or inactive users" {
    mock Env {
        get(k) => { if k == "SESSION_SECRET" { Some("test-secret") } else { None } }
    } in {
        mock Clock {
            now() => { DateTime.from_unix(1000) }
        } in {
            mock Sql {
                query_optional(_sql, params) => {
                    if params == [2] {
                        Ok(Some(UserRow { id: 2, email: "disabled@example.com", active: false }))
                    } else {
                        Ok(None)
                    }
                }
            } in {
                match verify_session(99, 2000)? {
                    AuthResult::Unauthorized => { assert_eq(true, true) }
                    _ => { assert_eq("unexpected", "Unauthorized (missing)") }
                }
                match verify_session(2, 2000)? {
                    AuthResult::Unauthorized => { assert_eq(true, true) }
                    _ => { assert_eq("unexpected", "Unauthorized (inactive)") }
                }
            }
        }
    }
}

test "verify_session returns Authenticated with HMAC signature for active user" {
    mock Env {
        get(k) => { if k == "SESSION_SECRET" { Some("test-secret") } else { None } }
    } in {
        mock Clock {
            now() => { DateTime.from_unix(1000) }
        } in {
            mock Sql {
                query_optional(_sql, params) => {
                    if params == [1] {
                        Ok(Some(UserRow { id: 1, email: "alice@example.com", active: true }))
                    } else {
                        Ok(None)
                    }
                }
            } in {
                let expected_sig = Crypto.hmac_sha256("test-secret", "1:2000")
                match verify_session(1, 2000)? {
                    AuthResult::Authenticated { user, signature } => {
                        assert_eq(user.id, 1)
                        assert_eq(user.email, "alice@example.com")
                        assert_eq(user.active, true)
                        assert_eq(signature, expected_sig)
                    }
                    _ => { assert_eq("unexpected", "Authenticated") }
                }
            }
        }
    }
}

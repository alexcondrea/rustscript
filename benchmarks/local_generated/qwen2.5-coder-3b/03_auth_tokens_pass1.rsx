pub struct UserRow { pub id: Int, pub email: String, pub active: Bool = true }
pub enum AuthResult { Authenticated { user: UserRow, signature: String }, Expired, MissingSecret, Unauthorized }

pub fn verify_session(user_id: Int, expires_unix: Int) -> Result<AuthResult, Error> !Sql, Env, Clock {
    let secret = Env.get("SESSION_SECRET")?;
    if secret.is_none() { return Ok(AuthResult::MissingSecret) }

    let now = Clock.now().unix();
    if now > expires_unix { return Ok(AuthResult::Expired) }

    let user = Sql.query_optional<UserRow>("SELECT id, email, active FROM users WHERE id = ?", [user_id])?;
    if user.is_none() || !user.active { return Ok(AuthResult::Unauthorized) }

    let sig = Crypto.hmac_sha256(secret, format!("{}:{}", user_id, expires_unix));
    Ok(AuthResult::Authenticated { user: user.unwrap(), signature: sig })
}

test "verify_session returns MissingSecret when SESSION_SECRET is missing" {
    mock Env {
        get("SESSION_SECRET") => None
    } in {
        assert_eq!(verify_session(1, 1630000000).unwrap(), AuthResult::MissingSecret)
    }
}

test "verify_session returns Expired when now > expires_unix" {
    mock Clock {
        now() => DateTime.parse("2021-12-31T23:59:59Z").unwrap()
    } in {
        assert_eq!(verify_session(1, 1630000000).unwrap(), AuthResult::Expired)
    }
}

test "verify_session returns Unauthorized when user is inactive" {
    mock Sql {
        query_optional(_sql, params) => {
            Ok(Some(UserRow { id: 1, email: "user@example.com".to_string(), active: false }))
        }
    } in {
        assert_eq!(verify_session(1, 1630000000).unwrap(), AuthResult::Unauthorized)
    }
}

test "verify_session returns Authenticated when all checks pass" {
    mock Env {
        get("SESSION_SECRET") => Some("secret".to_string())
    };
    mock Clock {
        now() => DateTime.parse("2021-12-31T23:59:59Z").unwrap()
    };
    mock Sql {
        query_optional(_sql, params) => {
            Ok(Some(UserRow { id: 1, email: "user@example.com".to_string(), active: true }))
        }
    } in {
        let user_id = 1;
        let expires_unix = 1630000000;
        let secret = "secret".to_string();
        let sig = Crypto.hmac_sha256(&secret, format!("{}:{}", user_id, expires_unix));
        assert_eq!(verify_session(user_id, expires_unix).unwrap(), AuthResult::Authenticated { user: UserRow { id: user_id, email: "user@example.com".to_string(), active: true }, signature: sig })
    }
}

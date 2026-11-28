# Benchmark Task 03: Multi-Capability Signed Session Guard (`!Sql, !Env, !Clock, !Crypto`)

Write a single self-contained RustScript module with:
1. `pub struct UserRow { pub id: Int, pub email: String, pub active: Bool = true }`
2. `pub enum AuthResult { Authenticated { user: UserRow, signature: String }, Expired, MissingSecret, Unauthorized }`
3. `pub fn verify_session(user_id: Int, expires_unix: Int) -> Result<AuthResult, Error> !Sql, Env, Clock`:
   - Reads `Env.get("SESSION_SECRET")`; if `None`, returns `Ok(AuthResult::MissingSecret)`.
   - Compares `Clock.now().unix()` against `expires_unix`; if `now > expires_unix`, returns `Ok(AuthResult::Expired)`.
   - Looks up user via `Sql.query_optional<UserRow>("SELECT id, email, active FROM users WHERE id = ?", [user_id])?`. If `None` or `!user.active`, returns `Ok(AuthResult::Unauthorized)`.
   - Computes `Crypto.hmac_sha256(secret, "${user.id}:${expires_unix}")` and returns `Ok(AuthResult::Authenticated { user: user, signature: sig })`.
4. Inline `test "..."` blocks using nested `mock Env`, `mock Clock`, and `mock Sql` to deterministically test all 4 `AuthResult` variants (`MissingSecret`, `Expired`, `Unauthorized`, and `Authenticated`).

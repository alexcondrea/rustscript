import crypto from "node:crypto";

export function sha256(data) {
  return crypto.createHash("sha256").update(data).digest("hex");
}

export function hash_password(password) {
  return Bun.password.hashSync(password);
}

export function verify_password(password, hash) {
  try {
    return Bun.password.verifySync(password, hash);
  } catch {
    return false;
  }
}

export function random_token(prefix, length) {
  const bytes = crypto.randomBytes(length);
  return prefix + bytes.toString("hex");
}

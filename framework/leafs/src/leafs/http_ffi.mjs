// framework/leafs/src/leafs/http_ffi.mjs
// Quarantined URL encoding/decoding helper for HTTP query strings and form bodies.

export function url_decode(raw) {
  try {
    return decodeURIComponent(String(raw).replace(/\+/g, " "));
  } catch {
    return String(raw);
  }
}

export function url_encode(raw) {
  return encodeURIComponent(String(raw));
}

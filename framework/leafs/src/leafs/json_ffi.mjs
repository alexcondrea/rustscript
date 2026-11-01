import { Ok, Error, toList } from "../gleam.mjs";
import { Some, None } from "../../gleam_stdlib/gleam/option.mjs";

export function string(val) {
  return JSON.stringify(val);
}

export function int(val) {
  return String(val);
}

export function float(val) {
  return String(val);
}

export function bool(val) {
  return val ? "true" : "false";
}

export function null_val() {
  return "null";
}

export function object(fields) {
  const parts = [];
  for (const pair of fields) {
    const key = JSON.stringify(pair[0]);
    const val = pair[1];
    parts.push(`${key}:${val}`);
  }
  return `{${parts.join(",")}}`;
}

export function array(items) {
  const parts = [];
  for (const item of items) {
    parts.push(item);
  }
  return `[${parts.join(",")}]`;
}

export function to_string(json) {
  return json;
}

export function parse(raw) {
  try {
    const val = JSON.parse(raw);
    return new Ok(val);
  } catch (err) {
    return new Error(String(err.message || err));
  }
}

export function get_string(val, key) {
  if (val && typeof val === "object" && key in val && typeof val[key] === "string") {
    return new Ok(val[key]);
  }
  return new Error(undefined);
}

export function get_int(val, key) {
  if (val && typeof val === "object" && key in val && typeof val[key] === "number") {
    return new Ok(Math.round(val[key]));
  }
  return new Error(undefined);
}

export function get_float(val, key) {
  if (val && typeof val === "object" && key in val && typeof val[key] === "number") {
    return new Ok(val[key]);
  }
  return new Error(undefined);
}

export function get_bool(val, key) {
  if (val && typeof val === "object" && key in val && typeof val[key] === "boolean") {
    return new Ok(val[key]);
  }
  return new Error(undefined);
}

export function get_object(val, key) {
  if (
    val &&
    typeof val === "object" &&
    key in val &&
    val[key] !== null &&
    typeof val[key] === "object" &&
    !Array.isArray(val[key])
  ) {
    return new Ok(val[key]);
  }
  return new Error(undefined);
}

export function get_list(val, key) {
  if (val && typeof val === "object" && key in val && Array.isArray(val[key])) {
    return new Ok(toList(val[key]));
  }
  return new Error(undefined);
}

export function get_optional_string(val, key) {
  if (val && typeof val === "object" && key in val && typeof val[key] === "string") {
    return new Some(val[key]);
  }
  return new None();
}

export function get_optional_int(val, key) {
  if (val && typeof val === "object" && key in val && typeof val[key] === "number") {
    return new Some(Math.round(val[key]));
  }
  return new None();
}

export function as_string(val) {
  if (typeof val === "string") {
    return new Ok(val);
  }
  return new Error(undefined);
}

export function as_int(val) {
  if (typeof val === "number") {
    return new Ok(Math.round(val));
  }
  return new Error(undefined);
}

export function as_float(val) {
  if (typeof val === "number") {
    return new Ok(val);
  }
  return new Error(undefined);
}

export function as_bool(val) {
  if (typeof val === "boolean") {
    return new Ok(val);
  }
  return new Error(undefined);
}

export function as_list(val) {
  if (Array.isArray(val)) {
    return new Ok(toList(val));
  }
  return new Error(undefined);
}

// test/e2e.test.mjs
// Over-the-wire E2E test using Bun test

import { test, expect, beforeAll, afterAll } from "bun:test";
import { createServer } from "../framework/server.mjs";

let server;
const TEST_PORT = 3982;
const BASE = `http://localhost:${TEST_PORT}`;

beforeAll(() => {
  server = createServer(TEST_PORT);
});

afterAll(() => {
  if (server) server.stop();
});

test("GET / renders HTML home page", async () => {
  const res = await fetch(`${BASE}/`);
  expect(res.status).toBe(200);
  expect(res.headers.get("content-type")).toContain("text/html");
  const html = await res.text();
  expect(html).toContain("Fitboard");
  expect(html).toContain("Browse Open Jobs");
});

test("GET /api/openapi.json returns valid OpenAPI doc", async () => {
  const res = await fetch(`${BASE}/api/openapi.json`);
  expect(res.status).toBe(200);
  expect(res.headers.get("content-type")).toContain("application/json");
  const data = await res.json();
  expect(data.openapi).toBe("3.0.0");
  expect(data.info.title).toBe("Fitboard API");
});

test("GET /agents.md returns agent discovery text", async () => {
  const res = await fetch(`${BASE}/agents.md`);
  expect(res.status).toBe(200);
  const text = await res.text();
  expect(text).toContain("# Fitboard Agent Instructions");
  expect(text).toContain("Bearer <fitboard_key>");
});

test("GET /llms.txt points to agents.md and openapi.json", async () => {
  const res = await fetch(`${BASE}/llms.txt`);
  expect(res.status).toBe(200);
  const text = await res.text();
  expect(text).toContain("/agents.md");
  expect(text).toContain("/openapi.json");
});

test("GET /unknown returns 404 JSON", async () => {
  const res = await fetch(`${BASE}/unknown/path`);
  expect(res.status).toBe(404);
  const data = await res.json();
  expect(data.error).toBe("not_found");
});

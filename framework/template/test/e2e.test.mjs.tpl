// test/e2e.test.mjs
// Over-the-wire HTTP E2E tests for the application

import path from "node:path";
import { test, expect, beforeAll, afterAll } from "bun:test";
import { createServer } from "__FRAMEWORK_REL_PATH__/runtime/server.mjs";

let server;
const TEST_PORT = 3982;
const BASE = `http://localhost:${TEST_PORT}`;
const APP_DIR = path.resolve(import.meta.dir, "..");

beforeAll(async () => {
  server = await createServer({
    appDir: APP_DIR,
    port: TEST_PORT,
    dbPath: ":memory:",
  });
});

afterAll(() => {
  if (server) server.stop();
});

test("GET / renders starter HTML page", async () => {
  const res = await fetch(`${BASE}/`);
  expect(res.status).toBe(200);
  expect(res.headers.get("content-type")).toContain("text/html");
  const html = await res.text();
  expect(html).toContain("Starter Application Ready");
});

test("GET /health returns status ok JSON", async () => {
  const res = await fetch(`${BASE}/health`);
  expect(res.status).toBe(200);
  expect(res.headers.get("content-type")).toContain("application/json");
  const data = await res.json();
  expect(data.status).toBe("ok");
});

test("GET /unknown returns 404 JSON", async () => {
  const res = await fetch(`${BASE}/unknown/path`);
  expect(res.status).toBe(404);
  const data = await res.json();
  expect(data.error).toBe("not_found");
});

// framework/runtime/server.mjs
// Generic Bun Runtime, Seeder Runner & Async Effect Interpreter for any Gleam + Leafs Application.

import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { Database } from "bun:sqlite";

function readAppName(appDir) {
  const tomlPath = path.join(appDir, "gleam.toml");
  const content = fs.readFileSync(tomlPath, "utf8");
  const match = content.match(/^name\s*=\s*"([^"]+)"/m);
  if (!match) {
    throw new Error(`Could not find package 'name' in ${tomlPath}`);
  }
  return match[1];
}

async function loadCompiledModules(appDir) {
  const appName = readAppName(appDir);
  const jsRoot = path.join(appDir, "build", "dev", "javascript");

  const preludeMod = await import(
    pathToFileURL(path.join(jsRoot, "prelude.mjs")).href
  );
  const optionMod = await import(
    pathToFileURL(path.join(jsRoot, "gleam_stdlib", "gleam", "option.mjs")).href
  );
  const httpMod = await import(
    pathToFileURL(path.join(jsRoot, "leafs", "leafs", "http.mjs")).href
  );
  const fxMod = await import(
    pathToFileURL(path.join(jsRoot, "leafs", "leafs", "fx.mjs")).href
  );
  const sqlMod = await import(
    pathToFileURL(path.join(jsRoot, "leafs", "leafs", "sql.mjs")).href
  );
  const cryptoMod = await import(
    pathToFileURL(path.join(jsRoot, "leafs", "leafs", "crypto.mjs")).href
  );
  const routerMod = await import(
    pathToFileURL(path.join(jsRoot, appName, "app", "router.mjs")).href
  );

  return {
    preludeMod,
    optionMod,
    httpMod,
    fxMod,
    sqlMod,
    cryptoMod,
    routerMod,
  };
}

function mapMethod(httpMod, str) {
  switch (str.toUpperCase()) {
    case "GET":
      return new httpMod.Get();
    case "POST":
      return new httpMod.Post();
    case "PATCH":
      return new httpMod.Patch();
    case "PUT":
      return new httpMod.Put();
    case "DELETE":
      return new httpMod.Delete();
    case "OPTIONS":
      return new httpMod.Options();
    case "HEAD":
      return new httpMod.Head();
    default:
      return new httpMod.Other(str);
  }
}

function unmapMethod(httpMod, m) {
  if (m instanceof httpMod.Get) return "GET";
  if (m instanceof httpMod.Post) return "POST";
  if (m instanceof httpMod.Patch) return "PATCH";
  if (m instanceof httpMod.Put) return "PUT";
  if (m instanceof httpMod.Delete) return "DELETE";
  if (m instanceof httpMod.Options) return "OPTIONS";
  if (m instanceof httpMod.Head) return "HEAD";
  if (m instanceof httpMod.Other) return m[0];
  return "GET";
}

export async function runEffect(effect, runtime, mods) {
  const { preludeMod, optionMod, httpMod, fxMod, sqlMod, cryptoMod } = mods;
  let current = effect;

  while (true) {
    if (current instanceof fxMod.Done) {
      return current.value;
    } else if (current instanceof fxMod.SqlExec) {
      const res = sqlMod.exec(runtime.db, current.sql);
      current = current.next(res);
    } else if (current instanceof fxMod.SqlRun) {
      const res = sqlMod.run(runtime.db, current.sql, current.params);
      current = current.next(res);
    } else if (current instanceof fxMod.SqlBatch) {
      const res = sqlMod.batch(runtime.db, current.statements);
      current = current.next(res);
    } else if (current instanceof fxMod.SqlQuery) {
      const res = sqlMod.query(runtime.db, current.sql, current.params);
      current = current.next(res);
    } else if (current instanceof fxMod.GetEnv) {
      const val = runtime.env[current.key];
      const opt =
        val !== undefined && val !== ""
          ? new optionMod.Some(String(val))
          : new optionMod.None();
      current = current.next(opt);
    } else if (current instanceof fxMod.NowUnix) {
      const now =
        typeof runtime.clock === "number"
          ? runtime.clock
          : Math.floor(Date.now() / 1000);
      current = current.next(now);
    } else if (current instanceof fxMod.RandomToken) {
      const tok = cryptoMod.random_token(current.prefix, current.bytes);
      current = current.next(tok);
    } else if (current instanceof fxMod.Log) {
      if (typeof runtime.logger === "function") {
        runtime.logger(current.message);
      } else {
        console.log(`[app] ${current.message}`);
      }
      current = current.next(undefined);
    } else if (current instanceof fxMod.Fetch) {
      const outReq = current.req;
      let gleamRes;
      try {
        if (typeof runtime.fetchImpl === "function") {
          gleamRes = await runtime.fetchImpl(outReq);
        } else {
          const headers = {};
          for (const [k, v] of outReq.headers) {
            headers[k] = v;
          }
          const method = unmapMethod(httpMod, outReq.method);
          const fetchOpts = { method, headers };
          if (method !== "GET" && method !== "HEAD" && outReq.body !== "") {
            fetchOpts.body = outReq.body;
          }
          const resp = await fetch(outReq.url, fetchOpts);
          const bodyText = await resp.text();
          const respHeaderPairs = [];
          for (const [k, v] of resp.headers.entries()) {
            respHeaderPairs.push([k, v]);
          }
          gleamRes = new preludeMod.Ok(
            new httpMod.Response(
              resp.status,
              preludeMod.toList(respHeaderPairs),
              bodyText,
            ),
          );
        }
      } catch (err) {
        gleamRes = new preludeMod.Error(String(err.message || err));
      }
      current = current.next(gleamRes);
    } else {
      throw new Error(`Unknown Effect variant: ${current?.constructor?.name}`);
    }
  }
}

export async function createServer(options = {}) {
  const appDir = path.resolve(options.appDir ?? process.env.APP_DIR ?? process.cwd());
  const port = options.port ?? parseInt(process.env.PORT || "3000", 10);
  const dbPath = options.dbPath ?? process.env.DB_PATH ?? path.join(appDir, "app.sqlite");
  const env = options.env ?? process.env;
  const fetchImpl = options.fetchImpl ?? null;
  const logger = options.logger ?? null;

  const mods = await loadCompiledModules(appDir);
  const db = new Database(dbPath);
  const runtime = { db, env, fetchImpl, logger };

  if (typeof mods.routerMod.boot === "function") {
    await runEffect(mods.routerMod.boot(), runtime, mods);
  }

  const server = Bun.serve({
    port,
    async fetch(bunReq) {
      const url = new URL(bunReq.url);
      const cleanPath = url.pathname;
      const segments = cleanPath.split("/").filter((s) => s.length > 0);

      const headerPairs = [];
      for (const [k, v] of bunReq.headers.entries()) {
        headerPairs.push([k, v]);
      }

      const queryPairs = [];
      for (const [k, v] of url.searchParams.entries()) {
        queryPairs.push([mods.httpMod.url_decode(k), mods.httpMod.url_decode(v)]);
      }

      const bodyText = await bunReq.text();

      const gleamReq = new mods.httpMod.Request(
        mapMethod(mods.httpMod, bunReq.method),
        cleanPath,
        mods.preludeMod.toList(segments),
        mods.preludeMod.toList(headerPairs),
        mods.preludeMod.toList(queryPairs),
        bodyText,
      );

      const gleamRes = await runEffect(
        mods.routerMod.handle(gleamReq),
        runtime,
        mods,
      );

      const responseHeaders = new Headers();
      if (gleamRes && gleamRes.headers) {
        for (const [k, v] of gleamRes.headers) {
          responseHeaders.append(k, v);
        }
      }

      return new Response(gleamRes.body, {
        status: gleamRes.status,
        headers: responseHeaders,
      });
    },
  });

  return server;
}

export async function runSeed(options = {}) {
  const appDir = path.resolve(options.appDir ?? process.env.APP_DIR ?? process.cwd());
  const dbPath = options.dbPath ?? process.env.DB_PATH ?? path.join(appDir, "app.sqlite");
  const env = options.env ?? process.env;

  const mods = await loadCompiledModules(appDir);
  const db = new Database(dbPath);
  const runtime = { db, env, fetchImpl: null, logger: null };

  if (typeof mods.routerMod.boot === "function") {
    await runEffect(mods.routerMod.boot(), runtime, mods);
  }
  if (typeof mods.routerMod.seed === "function") {
    const out = await runEffect(mods.routerMod.seed(), runtime, mods);
    if (typeof out === "string" && out.length > 0) {
      console.log(out);
    }
    return out;
  } else {
    throw new Error("Application router does not export a pub fn seed() -> Effect(String) function.");
  }
}

if (import.meta.main) {
  const mode = process.argv[2];
  if (mode === "seed") {
    await runSeed();
  } else {
    const srv = await createServer();
    console.log(`🚀 Server listening on http://localhost:${srv.port}`);
  }
}

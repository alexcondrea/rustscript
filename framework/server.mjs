// framework/server.mjs
// Generic Bun Runtime & Async Effect Interpreter for Gleam Applications

import { Database } from "bun:sqlite";
import { Ok, Error, toList } from "../build/dev/javascript/app_bench/gleam.mjs";
import {
  Some,
  None,
} from "../build/dev/javascript/gleam_stdlib/gleam/option.mjs";
import {
  Get,
  Post,
  Patch,
  Put,
  Delete,
  Options,
  Head,
  Other,
  Request,
  Response as GleamResponse,
  url_decode,
} from "../build/dev/javascript/app_bench/leafs/http.mjs";
import {
  Done,
  Fetch,
  SqlExec,
  SqlRun,
  SqlQuery,
  GetEnv,
  NowUnix,
  RandomToken,
} from "../build/dev/javascript/app_bench/leafs/fx.mjs";
import {
  exec as sqlExec,
  run as sqlRun,
  query as sqlQuery,
} from "../build/dev/javascript/app_bench/leafs/sql.mjs";
import { random_token as cryptoRandomToken } from "../build/dev/javascript/app_bench/leafs/crypto.mjs";
import * as router from "../build/dev/javascript/app_bench/app/router.mjs";

const DEFAULT_PORT = parseInt(process.env.PORT || "3000", 10);
const DEFAULT_DB_PATH = process.env.DB_PATH || "app.sqlite";

function mapMethod(str) {
  switch (str.toUpperCase()) {
    case "GET":
      return new Get();
    case "POST":
      return new Post();
    case "PATCH":
      return new Patch();
    case "PUT":
      return new Put();
    case "DELETE":
      return new Delete();
    case "OPTIONS":
      return new Options();
    case "HEAD":
      return new Head();
    default:
      return new Other(str);
  }
}

function unmapMethod(m) {
  if (m instanceof Get) return "GET";
  if (m instanceof Post) return "POST";
  if (m instanceof Patch) return "PATCH";
  if (m instanceof Put) return "PUT";
  if (m instanceof Delete) return "DELETE";
  if (m instanceof Options) return "OPTIONS";
  if (m instanceof Head) return "HEAD";
  if (m instanceof Other) return m[0];
  return "GET";
}

export async function runEffect(effect, runtime) {
  let current = effect;
  while (true) {
    if (current instanceof Done) {
      return current.value;
    } else if (current instanceof SqlExec) {
      const res = sqlExec(runtime.db, current.sql);
      current = current.next(res);
    } else if (current instanceof SqlRun) {
      const res = sqlRun(runtime.db, current.sql, current.params);
      current = current.next(res);
    } else if (current instanceof SqlQuery) {
      const res = sqlQuery(runtime.db, current.sql, current.params);
      current = current.next(res);
    } else if (current instanceof GetEnv) {
      const val = runtime.env[current.key];
      const opt =
        val !== undefined && val !== "" ? new Some(String(val)) : new None();
      current = current.next(opt);
    } else if (current instanceof NowUnix) {
      const now =
        typeof runtime.clock === "number"
          ? runtime.clock
          : Math.floor(Date.now() / 1000);
      current = current.next(now);
    } else if (current instanceof RandomToken) {
      const tok = cryptoRandomToken(current.prefix, current.bytes);
      current = current.next(tok);
    } else if (current instanceof Fetch) {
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
          const method = unmapMethod(outReq.method);
          const fetchOpts = {
            method,
            headers,
          };
          if (method !== "GET" && method !== "HEAD" && outReq.body !== "") {
            fetchOpts.body = outReq.body;
          }
          const resp = await fetch(outReq.url, fetchOpts);
          const bodyText = await resp.text();
          const respHeaderPairs = [];
          for (const [k, v] of resp.headers.entries()) {
            respHeaderPairs.push([k, v]);
          }
          gleamRes = new Ok(
            new GleamResponse(resp.status, toList(respHeaderPairs), bodyText),
          );
        }
      } catch (err) {
        gleamRes = new Error(String(err.message || err));
      }
      current = current.next(gleamRes);
    } else {
      throw new Error(`Unknown Effect variant: ${current?.constructor?.name}`);
    }
  }
}

export async function createServer(options = {}) {
  const port = options.port ?? DEFAULT_PORT;
  const dbPath = options.dbPath ?? DEFAULT_DB_PATH;
  const env = options.env ?? process.env;
  const fetchImpl = options.fetchImpl ?? null;

  const db = new Database(dbPath);
  const runtime = { db, env, fetchImpl };

  if (typeof router.boot === "function") {
    await runEffect(router.boot(), runtime);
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
        queryPairs.push([url_decode(k), url_decode(v)]);
      }

      const bodyText = await bunReq.text();

      const gleamReq = new Request(
        mapMethod(bunReq.method),
        cleanPath,
        toList(segments),
        toList(headerPairs),
        toList(queryPairs),
        bodyText,
      );

      const gleamRes = await runEffect(router.handle(gleamReq), runtime);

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

if (import.meta.main) {
  const srv = await createServer();
  console.log(`🚀 Application server listening on http://localhost:${srv.port}`);
}

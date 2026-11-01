// framework/server.mjs
// Bun HTTP Server Runner for Gleam Application

import { Database } from "bun:sqlite";
import { toList } from "../build/dev/javascript/fitboard_bench/gleam.mjs";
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
} from "../build/dev/javascript/fitboard_bench/leafs/http.mjs";
import { Context, handle } from "../build/dev/javascript/fitboard_bench/app/router.mjs";

const PORT = parseInt(process.env.PORT || "3000", 10);
const DB_PATH = process.env.DB_PATH || "fitboard.sqlite";
const XAI_API_KEY = process.env.XAI_API_KEY || "";
const BASE_URL = process.env.BASE_URL || `http://localhost:${PORT}`;

const db = new Database(DB_PATH);
const ctx = new Context(db, XAI_API_KEY, BASE_URL);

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

export function createServer(port = PORT) {
  const server = Bun.serve({
    port,
    async fetch(bunReq) {
      const url = new URL(bunReq.url);
      const cleanPath = url.pathname;
      const segments = cleanPath
        .split("/")
        .filter((s) => s.length > 0);

      const headerPairs = [];
      for (const [k, v] of bunReq.headers.entries()) {
        headerPairs.push([k, v]);
      }

      const queryPairs = [];
      for (const [k, v] of url.searchParams.entries()) {
        queryPairs.push([k, v]);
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

      const gleamRes = handle(gleamReq, ctx);

      const responseHeaders = new Headers();
      if (gleamRes && gleamRes.headers) {
        for (const [k, v] of gleamRes.headers) {
          responseHeaders.set(k, v);
        }
      }

      return new Response(gleamRes.body, {
        status: gleamRes.status,
        headers: responseHeaders,
      });
    },
  });

  console.log(`🚀 Fitboard server running at ${BASE_URL} (Port ${server.port})`);
  return server;
}

if (import.meta.main) {
  createServer();
}

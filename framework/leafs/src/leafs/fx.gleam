// framework/leafs/src/leafs/fx.gleam
// Platform Leaf: Roc-style "Effects as Data" (Free Monad) and deterministic test interpreter.

import gleam/list
import gleam/option.{type Option, None, Some}
import leafs/crypto
import leafs/http.{type OutboundRequest, type Response}
import leafs/sql.{type Db, type Row, type SqlVal, type Statement}

pub type Effect(a) {
  Done(value: a)
  Fetch(
    req: OutboundRequest,
    next: fn(Result(Response, String)) -> Effect(a),
  )
  SqlExec(sql: String, next: fn(Result(Nil, String)) -> Effect(a))
  SqlRun(
    sql: String,
    params: List(SqlVal),
    next: fn(Result(Int, String)) -> Effect(a),
  )
  SqlBatch(
    statements: List(Statement),
    next: fn(Result(Int, String)) -> Effect(a),
  )
  SqlQuery(
    sql: String,
    params: List(SqlVal),
    next: fn(Result(List(Row), String)) -> Effect(a),
  )
  GetEnv(key: String, next: fn(Option(String)) -> Effect(a))
  NowUnix(next: fn(Int) -> Effect(a))
  RandomToken(prefix: String, bytes: Int, next: fn(String) -> Effect(a))
  Log(message: String, next: fn(Nil) -> Effect(a))
}

// Effect constructors (used with Gleam's `use` syntax)
pub fn done(value: a) -> Effect(a) {
  Done(value)
}

pub fn fetch(
  req: OutboundRequest,
  next: fn(Result(Response, String)) -> Effect(a),
) -> Effect(a) {
  Fetch(req, next)
}

pub fn sql_exec(
  sql_str: String,
  next: fn(Result(Nil, String)) -> Effect(a),
) -> Effect(a) {
  SqlExec(sql_str, next)
}

pub fn sql_run(
  sql_str: String,
  params: List(SqlVal),
  next: fn(Result(Int, String)) -> Effect(a),
) -> Effect(a) {
  SqlRun(sql_str, params, next)
}

pub fn sql_batch(
  statements: List(Statement),
  next: fn(Result(Int, String)) -> Effect(a),
) -> Effect(a) {
  SqlBatch(statements, next)
}

pub fn sql_query(
  sql_str: String,
  params: List(SqlVal),
  next: fn(Result(List(Row), String)) -> Effect(a),
) -> Effect(a) {
  SqlQuery(sql_str, params, next)
}

pub fn env(key: String, next: fn(Option(String)) -> Effect(a)) -> Effect(a) {
  GetEnv(key, next)
}

pub fn now_unix(next: fn(Int) -> Effect(a)) -> Effect(a) {
  NowUnix(next)
}

pub fn random_token(
  prefix: String,
  bytes: Int,
  next: fn(String) -> Effect(a),
) -> Effect(a) {
  RandomToken(prefix, bytes, next)
}

pub fn log(message: String, next: fn(Nil) -> Effect(a)) -> Effect(a) {
  Log(message, next)
}

// Ergonomic short-circuiting unwrap inside an Effect pipeline
pub fn try(
  res: Result(ok, err),
  on_error: fn(err) -> a,
  next: fn(ok) -> Effect(a),
) -> Effect(a) {
  case res {
    Ok(val) -> next(val)
    Error(e) -> Done(on_error(e))
  }
}

pub fn map(effect: Effect(a), f: fn(a) -> b) -> Effect(b) {
  case effect {
    Done(v) -> Done(f(v))
    Fetch(r, k) -> Fetch(r, fn(res) { map(k(res), f) })
    SqlExec(s, k) -> SqlExec(s, fn(res) { map(k(res), f) })
    SqlRun(s, p, k) -> SqlRun(s, p, fn(res) { map(k(res), f) })
    SqlBatch(stmts, k) -> SqlBatch(stmts, fn(res) { map(k(res), f) })
    SqlQuery(s, p, k) -> SqlQuery(s, p, fn(res) { map(k(res), f) })
    GetEnv(key, k) -> GetEnv(key, fn(res) { map(k(res), f) })
    NowUnix(k) -> NowUnix(fn(res) { map(k(res), f) })
    RandomToken(pr, b, k) -> RandomToken(pr, b, fn(res) { map(k(res), f) })
    Log(msg, k) -> Log(msg, fn(res) { map(k(res), f) })
  }
}

pub fn then(effect: Effect(a), next: fn(a) -> Effect(b)) -> Effect(b) {
  case effect {
    Done(v) -> next(v)
    Fetch(r, k) -> Fetch(r, fn(res) { then(k(res), next) })
    SqlExec(s, k) -> SqlExec(s, fn(res) { then(k(res), next) })
    SqlRun(s, p, k) -> SqlRun(s, p, fn(res) { then(k(res), next) })
    SqlBatch(stmts, k) -> SqlBatch(stmts, fn(res) { then(k(res), next) })
    SqlQuery(s, p, k) -> SqlQuery(s, p, fn(res) { then(k(res), next) })
    GetEnv(key, k) -> GetEnv(key, fn(res) { then(k(res), next) })
    NowUnix(k) -> NowUnix(fn(res) { then(k(res), next) })
    RandomToken(pr, b, k) -> RandomToken(pr, b, fn(res) { then(k(res), next) })
    Log(msg, k) -> Log(msg, fn(res) { then(k(res), next) })
  }
}

// Deterministic Test World Interpreter (Zero network calls in unit tests!)
pub type World {
  World(
    db: Db,
    env_vars: List(#(String, String)),
    fake_fetch: fn(OutboundRequest) -> Result(Response, String),
    clock_unix: Int,
  )
}

pub fn default_world(db: Db) -> World {
  World(
    db: db,
    env_vars: [],
    fake_fetch: fn(_req) {
      Error("Network disabled in default_world; configure with_fake_fetch")
    },
    clock_unix: 1_760_000_000,
  )
}

pub fn with_env(world: World, key: String, val: String) -> World {
  World(..world, env_vars: [#(key, val), ..world.env_vars])
}

pub fn with_fake_fetch(
  world: World,
  handler: fn(OutboundRequest) -> Result(Response, String),
) -> World {
  World(..world, fake_fetch: handler)
}

pub fn with_clock(world: World, unix_ts: Int) -> World {
  World(..world, clock_unix: unix_ts)
}

pub fn run_world(effect: Effect(a), world: World) -> a {
  case effect {
    Done(v) -> v
    Fetch(req, k) -> {
      let res = world.fake_fetch(req)
      run_world(k(res), world)
    }
    SqlExec(s, k) -> {
      let res = sql.exec(world.db, s)
      run_world(k(res), world)
    }
    SqlRun(s, p, k) -> {
      let res = sql.run(world.db, s, p)
      run_world(k(res), world)
    }
    SqlBatch(stmts, k) -> {
      let res = sql.batch(world.db, stmts)
      run_world(k(res), world)
    }
    SqlQuery(s, p, k) -> {
      let res = sql.query(world.db, s, p)
      run_world(k(res), world)
    }
    GetEnv(key, k) -> {
      let found =
        list.find_map(world.env_vars, fn(pair) {
          let #(ek, ev) = pair
          case ek == key {
            True -> Ok(ev)
            False -> Error(Nil)
          }
        })
      let opt = case found {
        Ok(v) -> Some(v)
        Error(Nil) -> None
      }
      run_world(k(opt), world)
    }
    NowUnix(k) -> run_world(k(world.clock_unix), world)
    RandomToken(prefix, bytes, k) -> {
      let tok = crypto.random_token(prefix, bytes)
      run_world(k(tok), world)
    }
    Log(_msg, k) -> run_world(k(Nil), world)
  }
}

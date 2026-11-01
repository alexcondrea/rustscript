// src/app/router.gleam
// 100% Pure Gleam Application Router

import leafs/http.{type Request, type Response, Get}
import leafs/sql.{type Db}
import leafs/json
import leafs/ui

pub type Context {
  Context(
    db: Db,
    xai_api_key: String,
    base_url: String,
  )
}

pub fn handle(req: Request, ctx: Context) -> Response {
  case req.method, req.path_segments {
    Get, [] ->
      http.html(
        200,
        ui.render(ui.page_shell("Home", "/", ui.div([ui.class("py-8")], [
          ui.h1([ui.class("text-3xl font-extrabold text-slate-900 tracking-tight")], [
            ui.text("Fitboard"),
          ]),
          ui.p([ui.class("mt-2 text-slate-600 text-lg")], [
            ui.text("The job board designed for humans through their AI assistants."),
          ]),
          ui.div([ui.class("mt-6 flex gap-3")], [
            ui.a([ui.href("/jobs"), ui.class("px-4 py-2 rounded-lg bg-indigo-600 text-white font-medium hover:bg-indigo-700")], [
              ui.text("Browse Open Jobs"),
            ]),
            ui.a([ui.href("/connect"), ui.class("px-4 py-2 rounded-lg border border-slate-300 font-medium hover:bg-slate-50")], [
              ui.text("Connect Assistant"),
            ]),
          ]),
        ]))),
      )

    Get, ["agents.md"] ->
      http.text(
        200,
        "# Fitboard Agent Instructions\n\nBase URL: "
          <> ctx.base_url
          <> "\nAuth: Bearer <fitboard_key>\nOpenAPI: "
          <> ctx.base_url
          <> "/openapi.json\n\nWhen posting a job: POST /api/jobs only after user confirmation.\nWhen finding jobs: POST /api/matches with CV text.",
      )

    Get, ["llms.txt"] ->
      http.text(
        200,
        ctx.base_url
          <> "/agents.md\n"
          <> ctx.base_url
          <> "/openapi.json\n",
      )

    Get, ["api", "openapi.json"] ->
      http.json(
        200,
        json.object([
          #("openapi", json.string("3.0.0")),
          #("info", json.object([
            #("title", json.string("Fitboard API")),
            #("version", json.string("1.0.0")),
          ])),
        ])
        |> json.to_string,
      )

    _, _ ->
      http.json(
        404,
        json.object([
          #("error", json.string("not_found")),
          #("message", json.string("The requested route does not exist.")),
        ])
        |> json.to_string,
      )
  }
}

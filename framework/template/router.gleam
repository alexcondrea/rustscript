// framework/template/router.gleam
// Blank starter application router. Agents build application routes and domain logic in src/app/.

import leafs/fx.{type Effect}
import leafs/http.{type Request, type Response, Get}
import leafs/json
import leafs/ui

pub fn boot() -> Effect(Result(Int, String)) {
  // Optional schema setup run when the server boots
  fx.done(Ok(0))
}

pub fn handle(req: Request) -> Effect(Response) {
  case req.method, req.path_segments {
    Get, [] ->
      fx.done(
        http.html(
          200,
          ui.render(
            ui.page_shell(
              "Welcome",
              "App",
              [#("Home", "/")],
              "/",
              ui.div([ui.class("py-8")], [
                ui.h1([ui.class("text-2xl font-bold")], [
                  ui.text("Starter Application Ready"),
                ]),
              ]),
            ),
          ),
        ),
      )

    Get, ["health"] ->
      fx.done(
        http.json(
          200,
          json.object([#("status", json.string("ok"))]) |> json.to_string,
        ),
      )

    _, _ ->
      fx.done(
        http.json(
          404,
          json.object([
            #("error", json.string("not_found")),
            #("message", json.string("Route not found")),
          ])
          |> json.to_string,
        ),
      )
  }
}

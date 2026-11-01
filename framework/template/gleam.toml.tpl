name = "__APP_NAME__"
version = "0.1.0"
target = "javascript"

[javascript]
runtime = "bun"

[dependencies]
gleam_stdlib = ">= 1.0.0 and < 2.0.0"
leafs = { path = "__LEAFS_REL_PATH__" }

[dev_dependencies]
gleeunit = ">= 1.0.0 and < 2.0.0"

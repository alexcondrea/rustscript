//! Native standard modules of RustScript (every `std/*` module: capabilities
//! such as `std/sql` and `std/http`, pure ones such as `std/json` and
//! `std/text`), their frozen `.rsx` contracts, and the Tokio/Axum HTTP server.

use std::sync::Arc;

use rsc_diagnostics::std_functions_name;
use rsc_ir::IrEnumDef;
use rsc_vm::{CompiledProgram, EnumData, EnumVal, Value, Vm};

pub mod clock;
mod cookies;
pub mod crypto;
pub mod der;
pub mod dts;
pub mod encoding;
pub mod env;
pub mod errors;
pub mod fs;
mod host_errors;
pub mod html;
pub mod http;
pub mod image;
pub mod json;
#[cfg(test)]
mod live_tests;
pub mod log;
pub mod mail;
pub mod math;
pub mod net;
pub mod path;
pub mod proc;
pub mod random;
pub mod regexp;
pub mod server;
mod serving;
pub mod sql;
pub mod state;
pub mod std_contracts;
pub mod std_modules;
pub mod template;
mod tls;
pub mod url;
pub mod xml;

pub use dts::emit_typescript_dts;
pub use server::{
    ServerSettings, ServerTls, serve_http, serve_http_async, serve_http_on, serve_http_until,
};
pub use sql::SqlState;
pub use std_contracts::{
    ERROR_DECL, Export, STD_MODULES_WITH_ERROR, check_imports, exports_of, leaf_contract,
    list_std_leafs, preamble_for_imports, std_exports,
};
pub use std_modules::{
    parse_std_preamble, resolve_std_calls, std_extension_methods, std_function_qualifiers,
};

/// Attaches all standard Capability Leafs (`Sql`, `Http`, `Crypto`, `Fs`,
/// `Env`, `Clock`, `Proc`, `Log`) and the `Json` builtin extension
/// (`json::decode<T>`, `json::parse`) onto a `Vm`.
pub fn attach_std_leafs(vm: &mut Vm, sql_state: SqlState) {
    vm.register_capability("Sql", sql::make_sql_handler(sql_state));
    vm.register_capability("Http", http::make_http_handler());
    vm.pass_lazy_fields_to("Http", "proxy");
    vm.set_http_server_host(Arc::new(server::serve_program));
    vm.register_capability(std_functions_name("http"), http::make_http_handler());
    vm.register_capability("Crypto", crypto::make_crypto_handler());
    vm.register_capability(std_functions_name("crypto"), crypto::make_crypto_handler());
    vm.register_capability("Fs", fs::make_fs_handler());
    vm.register_capability("Env", env::make_env_handler());
    vm.register_capability(std_functions_name("env"), env::make_env_functions_handler());
    vm.register_capability("Clock", clock::make_clock_handler());
    vm.register_capability("Proc", proc::make_proc_handler());
    vm.register_capability("Log", log::make_log_handler());
    vm.register_capability("Random", random::make_random_handler());
    vm.register_capability(std_functions_name("url"), url::make_url_handler());
    vm.register_capability(std_functions_name("net"), net::make_net_functions_handler());
    vm.register_capability("Net", net::make_net_handler());
    vm.register_capability(
        std_functions_name("mail"),
        mail::make_mail_functions_handler(),
    );
    vm.register_capability("Mail", mail::make_mail_handler());
    vm.register_capability("State", state::make_state_handler());
    vm.register_capability(std_functions_name("image"), image::make_image_handler());
    vm.register_capability(
        std_functions_name("encoding"),
        encoding::make_encoding_handler(),
    );
    vm.register_capability(std_functions_name("math"), math::make_math_handler());
    vm.register_capability(std_functions_name("path"), path::make_path_handler());
    vm.register_capability(std_functions_name("errors"), errors::make_errors_handler());
    vm.register_capability(std_functions_name("regex"), regexp::make_regex_handler());
    vm.register_capability(std_functions_name("html"), html::make_html_handler());
    vm.register_capability(std_functions_name("xml"), xml::make_xml_handler());
    vm.register_capability(
        std_functions_name("template"),
        template::make_template_handler(),
    );
    vm.set_builtin_extension(Arc::new(json::handle_json_builtin));
}

/// The enum `name` when no variant of it carries data: SQL and JSON hold
/// such an enum as the name of its variant.
pub(crate) fn unit_enum<'a>(name: &str, program: &'a CompiledProgram) -> Option<&'a IrEnumDef> {
    program.enums.get(name).filter(|def| def.is_unit_only())
}

/// The variant that `text` names, or the error that shows the value as
/// `shown`, prefixed with `place` (`column `status``, `field `status``).
pub(crate) fn unit_enum_from_text(
    def: &IrEnumDef,
    text: Option<&str>,
    shown: &str,
    place: Option<&str>,
) -> Result<Value, String> {
    match text.and_then(|text| def.unit_variant(text)) {
        Some(variant) => Ok(Value::Enum(Arc::new(EnumVal {
            enum_name: def.name.clone(),
            variant: variant.to_string(),
            data: EnumData::Unit,
        }))),
        None => Err(def.not_a_variant(place, shown)),
    }
}

pub(crate) fn make_ok_result(val: Value) -> Value {
    Value::Result {
        is_ok: true,
        val: Box::new(val),
    }
}

pub(crate) fn make_error_result(msg: String) -> Value {
    std_error_result(msg)
}

/// The standard `Error { message }` of kind `Internal`. Every module that
/// can return one declares it, and no other type has its name there (a file
/// that declares its own `Error` next to such an import does not compile).
pub fn std_error(msg: String) -> Value {
    rsc_vm::std_error_value(msg, rsc_vm::ERROR_KIND_INTERNAL)
}

/// `Err(Error { message })` of kind `Internal`.
pub fn std_error_result(msg: String) -> Value {
    std_error_result_of_kind(msg, rsc_vm::ERROR_KIND_INTERNAL)
}

/// `Err(Error { message, kind })`.
pub fn std_error_result_of_kind(msg: String, kind: &str) -> Value {
    Value::Result {
        is_ok: false,
        val: Box::new(rsc_vm::std_error_value(msg, kind)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsc_ir::lower_module;
    use rsc_parser::parse_source;
    use rsc_typeck::check_module;
    use rsc_vm::{EnumData, EnumVal, StructVal, Value, compile_program};

    /// `src` with the standard declarations it imports, type-checked.
    fn checked_with_preamble(src: &str) -> (rsc_parser::ast::Module, rsc_typeck::TypeEnv) {
        let (mut user_mod, p_diags) = parse_source(0, src);
        assert!(p_diags.is_empty(), "parse errors on source: {p_diags:#?}");
        let call_diags = resolve_std_calls(&mut user_mod, &|_| false);
        assert!(call_diags.is_empty(), "module call errors: {call_diags:#?}");
        let preamble = preamble_for_imports(&user_mod);
        let (mut module, p_diags2) = parse_std_preamble(1, &preamble);
        assert!(
            p_diags2.is_empty(),
            "parse errors in the preamble: {p_diags2:#?}"
        );
        module.items.extend(user_mod.items);
        let (env, t_diags) = check_module(&module);
        assert!(t_diags.is_empty(), "type errors: {t_diags:#?}");
        (module, env)
    }

    fn compile_with_preamble(src: &str, sql_state: SqlState) -> Vm {
        let (module, env) = checked_with_preamble(src);
        let ir = lower_module(&module, &env);
        let compiled = compile_program(&ir);
        let mut vm = Vm::new(compiled);
        attach_std_leafs(&mut vm, sql_state);
        vm
    }

    #[test]
    fn contracts_parse_and_deduplicate_shared_error_type() {
        assert_eq!(
            list_std_leafs(),
            &[
                "std/sql",
                "std/http",
                "std/json",
                "std/crypto",
                "std/fs",
                "std/env",
                "std/clock",
                "std/proc",
                "std/log",
                "std/list",
                "std/map",
                "std/text",
                "std/url",
                "std/encoding",
                "std/math",
                "std/random",
                "std/path",
                "std/regex",
                "std/html",
                "std/xml",
                "std/net",
                "std/mail",
                "std/state",
                "std/image",
                "std/template",
                "std/errors",
            ]
        );
        for path in list_std_leafs() {
            let contract = leaf_contract(path).expect("contract exists");
            let text = leaf_contract("std/text").expect("contract exists");
            let marked = if *path == "std/text" {
                format!("// {path}\n{contract}")
            } else {
                format!("// std/text\n{text}\n// {path}\n{contract}")
            };
            let (m, pd) = parse_std_preamble(0, &marked);
            assert!(pd.is_empty(), "parse errors in {path}: {pd:#?}");
            let (_, td) = check_module(&m);
            assert!(td.is_empty(), "type errors in {path}: {td:#?}");
        }
        assert!(leaf_contract("std/unknown").is_none());

        let combined_src = r#"
use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/crypto::{Crypto}
use std/json::{Json}
use std/fs::{Fs}
use std/env::{Env}
use std/clock::{Clock}
use std/proc::{Proc, ProcOutput}
use std/log::{Log}
"#;
        let (m, pd) = parse_source(0, combined_src);
        assert!(pd.is_empty());
        let preamble = preamble_for_imports(&m);
        assert_eq!(preamble.matches("pub struct Error").count(), 1);

        let (pm, pd2) = parse_std_preamble(0, &preamble);
        assert!(pd2.is_empty(), "preamble parse errors: {pd2:#?}");
        let (_, td2) = check_module(&pm);
        assert!(td2.is_empty(), "preamble type errors: {td2:#?}");
    }

    #[test]
    fn degrees_spec_runs_end_to_end_against_real_in_memory_sqlite() {
        let degrees_src = r#"
use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/list
use std/text

pub struct DegreeRow {
    pub id: Int,
    pub code: String,
    pub years: Int = 3,
}

pub struct DegreeLabelRow {
    pub degree_id: Int,
    pub lang: String,
    pub label: String,
}

pub struct Degree {
    pub id: Int,
    pub code: String,
    pub years: Int,
    pub labels: Map<String, String>,
}

pub fn DegreeList(degrees: List<Degree>, lang: String) -> Html {
    <section class="degrees">
        <h1>"University Degrees"</h1>
        <ul class="grid">
            ${for d in degrees {
                let title = d.labels[lang] ?? d.labels["en"] ?? d.code
                <li data-id=${"${d.id}"}>
                    <strong>${title}</strong>
                    <span>"${d.code} · ${d.years} years"</span>
                </li>
            }}
        </ul>
    </section>
}

fn load_all_degrees() -> Result<List<Degree>, Error> !Sql {
    let rows = Sql.query<DegreeRow>(
        """
        SELECT id, code, years
        FROM degree
        ORDER BY code ASC
        """,
    )?

    let label_rows = Sql.query<DegreeLabelRow>(
        """
        SELECT degree_id, lang, label
        FROM degree_label
        """,
    )?

    let by_degree = label_rows.group_by(fn(r) { r.degree_id })

    let degrees = for row in rows {
        var labels: Map<String, String> = {}
        for item in by_degree[row.id] ?? [] {
            labels[item.lang] = item.label
        }
        Degree {
            id: row.id,
            code: row.code,
            years: row.years,
            labels: labels,
        }
    }

    Ok(degrees)
}

fn load_degree_by_id(id: Int) -> Result<Degree?, Error> !Sql {
    let Some(row) = Sql.query_optional<DegreeRow>(
        "SELECT id, code, years FROM degree WHERE id = ?",
        [id],
    )? else {
        return Ok(None)
    }

    let label_rows = Sql.query<DegreeLabelRow>(
        "SELECT degree_id, lang, label FROM degree_label WHERE degree_id = ?",
        [id],
    )?

    var labels: Map<String, String> = {}
    for item in label_rows {
        labels[item.lang] = item.label
    }

    Ok(Some(Degree {
        id: row.id,
        code: row.code,
        years: row.years,
        labels: labels,
    }))
}

pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["degrees"]) => {
            let degrees = load_all_degrees()?
            let lang = req.query["lang"] ?? "en"

            if req.accepts_html() {
                Ok(http::html(DegreeList(degrees, lang)))
            } else {
                Ok(http::json(degrees))
            }
        }

        (Method::Get, ["degrees", raw_id]) => {
            let Some(id) = Int.parse(raw_id) else {
                return Ok(http::bad_request("Invalid degree id: ${raw_id}"))
            }

            let Some(degree) = load_degree_by_id(id)? else {
                return Ok(http::not_found("Degree ${id} not found"))
            }

            Ok(http::json(degree))
        }

        _ => Ok(http::not_found("Not found")),
    }
}

pub fn main() -> Result<(), Error> !Sql {
    let html_res = routes(Request.get("/degrees?lang=ro").with_header("Accept", "text/html"))?
    assert_eq(html_res.status, 200)
    assert(html_res.body_text().contains("Informatică"))

    let json_res = routes(Request.get("/degrees"))?
    assert_eq(json_res.status, 200)
    assert(json_res.body_text().contains("BSC-CS"))

    let one_res = routes(Request.get("/degrees/1"))?
    assert_eq(one_res.status, 200)
    assert(one_res.body_text().contains("Computer Science"))

    let missing = routes(Request.get("/degrees/999"))?
    assert_eq(missing.status, 404)

    let bad = routes(Request.get("/degrees/not-an-int"))?
    assert_eq(bad.status, 400)
    Ok(())
}
"#;
        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        sql_state
            .execute_batch(
                "CREATE TABLE degree (id INTEGER PRIMARY KEY, code TEXT NOT NULL, years INTEGER NOT NULL);
                 CREATE TABLE degree_label (degree_id INTEGER NOT NULL, lang TEXT NOT NULL, label TEXT NOT NULL);
                 INSERT INTO degree (id, code, years) VALUES (1, 'BSC-CS', 3);
                 INSERT INTO degree_label (degree_id, lang, label) VALUES (1, 'en', 'Computer Science');
                 INSERT INTO degree_label (degree_id, lang, label) VALUES (1, 'ro', 'Informatică');",
            )
            .expect("seed sqlite");

        let mut vm = compile_with_preamble(degrees_src, sql_state);
        let res = vm.run_main().expect("main execution succeeds");
        assert_eq!(
            res,
            Value::Result {
                is_ok: true,
                val: Box::new(Value::Unit),
            }
        );
    }

    #[test]
    fn sql_errors_and_unselected_field_defaults_work_cleanly() {
        let src = r#"
use std/sql::{Sql}

pub struct ItemRow {
    pub id: Int,
    pub title: String,
    pub weight: Int = 7,
    pub note: String?,
}

pub fn run_checks() -> Result<Bool, Error> !Sql {
    Sql.execute("CREATE TABLE item (id INTEGER PRIMARY KEY, title TEXT NOT NULL)")?
    Sql.execute("INSERT INTO item (id, title) VALUES (?, ?)", [1, "Widget"])?
    let rows = Sql.query<ItemRow>("SELECT id, title FROM item")?
    assert_eq(rows.len(), 1)
    let first = rows[0] ?? ItemRow { id: 0, title: "", note: None }
    assert_eq(first.weight, 7)
    assert(first.note == None)

    let bad = Sql.query<ItemRow>("SELECT * FROM nonexistent_table")
    assert(match bad { Ok(_) => false, Err(_) => true })
    Ok(true)
}
"#;
        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        let mut vm = compile_with_preamble(src, sql_state);
        let res = vm
            .call_named("run_checks", &[])
            .expect("run_checks succeeds");
        assert_eq!(
            res,
            Value::Result {
                is_ok: true,
                val: Box::new(Value::Bool(true)),
            }
        );
    }

    #[test]
    fn json_decode_handles_structs_flat_enums_decimals_and_parse() {
        let src = r#"
use std/json::{Json, Error}

pub enum OrderStatus {
    Pending,
    Paid { receipt_id: String },
    Failed { code: Int },
}

pub struct Order {
    pub id: Int,
    pub total: Decimal,
    pub status: OrderStatus,
    pub note: String?,
    pub currency: String = "USD",
}

pub fn parse_sample() -> Result<Json, Error> {
    json::parse("{\"ok\":true,\"items\":[1,2]}")
}

test "json::decode<OrderStatus> and json::decode<Order>" {
    let paid = json::decode<OrderStatus>("{\"type\":\"Paid\",\"receipt_id\":\"rcpt_99\"}")?
    match paid {
        OrderStatus::Paid { receipt_id } => assert_eq(receipt_id, "rcpt_99"),
        _ => assert(false),
    }

    let pending = json::decode<OrderStatus>("{\"type\":\"Pending\"}")?
    assert_eq(pending, OrderStatus::Pending)

    let raw = "{\"id\":42,\"total\":\"19.95\",\"status\":{\"type\":\"Paid\",\"receipt_id\":\"r1\"}}"
    let order = json::decode<Order>(raw)?
    assert_eq(order.id, 42)
    assert_eq(order.total, 19.95d)
    assert_eq(order.currency, "USD")
    assert(order.note == None)

    let bad = json::decode<OrderStatus>("{\"type\":\"Unknown\"}")
    assert(match bad { Ok(_) => false, Err(_) => true })
}
"#;
        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        let mut vm = compile_with_preamble(src, sql_state);
        let outcomes = vm.run_tests();
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].passed, "failed: {:?}", outcomes[0].error);

        let parsed = vm
            .call_named("parse_sample", &[])
            .expect("parse_sample succeeds");
        let Value::Result { is_ok: true, val } = parsed else {
            panic!("expected Ok(Json), got {parsed:?}");
        };
        let Value::Enum(ev) = *val else {
            panic!("expected Json enum");
        };
        assert_eq!(ev.enum_name, "Json");
        assert_eq!(ev.variant, "Obj");
    }

    #[test]
    fn crypto_hash_hmac_argon2_and_random_token() {
        let src = r#"
use std/crypto::{Crypto}

pub fn verify_crypto() -> Result<Bool, Error> !Crypto {
    let digest = crypto::hash(Bytes.from_utf8("abc")).to_hex()
    assert_eq(digest, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")

    let mac = crypto::hmac(Bytes.from_utf8("key"), Bytes.from_utf8("The quick brown fox jumps over the lazy dog")).to_hex()
    assert_eq(mac, "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8")

    let pw_hash = Crypto.hash_password("hunter2")?
    assert(crypto::verify_password("hunter2", pw_hash))
    assert(!crypto::verify_password("wrong", pw_hash))
    assert(!crypto::verify_password("hunter2", "not-a-phc-hash"))

    let t1 = Crypto.random_token(16)
    let t2 = Crypto.random_token(16)
    assert_eq(t1.len(), 32)
    assert(t1 != t2)
    Ok(true)
}
"#;
        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        let mut vm = compile_with_preamble(src, sql_state);
        let res = vm
            .call_named("verify_crypto", &[])
            .expect("verify_crypto succeeds");
        assert_eq!(
            res,
            Value::Result {
                is_ok: true,
                val: Box::new(Value::Bool(true)),
            }
        );
    }

    #[test]
    fn http_pure_helpers_and_safe_static_files() {
        let temp_dir =
            std::env::temp_dir().join(format!("rsc_leafs_static_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(temp_dir.join("assets")).unwrap();
        std::fs::write(temp_dir.join("index.html"), "<h1>Home</h1>").unwrap();
        std::fs::write(temp_dir.join("assets/app.js"), "console.log(1);").unwrap();

        let dir_str = temp_dir.to_string_lossy().replace('\\', "\\\\");
        let src = format!(
            r#"
use std/http::{{Http, Method, Request, Response, Error}}

test "Http helpers and Request/Response builders" {{
    let txt = http::text("hello", 201).with_header("x-custom", "yes")
    assert_eq(txt.status, 201)
    assert_eq(txt.body_text(), "hello")
    assert_eq(txt.headers["x-custom"] ?? "", "yes")

    let redir = http::redirect("/login")
    assert_eq(redir.status, 302)
    assert_eq(redir.headers["location"] ?? "", "/login")

    let post_req = Request.post("/submit", "payload")
    assert_eq(post_req.method, Method::Post)
    assert_eq(post_req.body, "payload")
}}

pub fn static_files_are_served_safely() -> Bool !Http {{
    let js = Http.static_file("{dir_str}", Request.get("/assets/app.js"))
    assert(js != None)
    let js_res = js ?? http::not_found()
    assert_eq(js_res.body_text(), "console.log(1);")

    let traversal = Http.static_file("{dir_str}", Request.get("/../../etc/passwd"))
    traversal == None
}}
"#
        );

        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        let mut vm = compile_with_preamble(&src, sql_state);
        let outcomes = vm.run_tests();
        let served = vm.call_named("static_files_are_served_safely", &[]);
        let _ = std::fs::remove_dir_all(&temp_dir);
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].passed, "failed: {:?}", outcomes[0].error);
        assert!(
            matches!(served, Ok(Value::Bool(true))),
            "served: {served:?}"
        );
    }

    #[test]
    fn server_request_and_response_conversion_helpers() {
        let req = server::build_rsc_request(
            &axum::http::Method::POST,
            &"/degrees/1?lang=ro".parse().unwrap(),
            &axum::http::HeaderMap::new(),
            "{\"ok\":true}".to_string(),
            b"{\"ok\":true}".to_vec(),
            None,
        );
        let Value::Struct(s) = req else {
            panic!("expected Request struct");
        };
        assert_eq!(s.name, "Request");
        assert!(
            s.fields
                .iter()
                .any(|(k, v)| k == "path" && v == &Value::String(Arc::new("/degrees/1".into())))
        );
        assert!(s.fields.iter().any(|(k, v)| k == "method"
            && v == &Value::Enum(Arc::new(EnumVal {
                enum_name: "Method".into(),
                variant: "Post".into(),
                data: EnumData::Unit,
            }))));

        let resp_val = Value::Result {
            is_ok: true,
            val: Box::new(Value::Struct(Arc::new(StructVal {
                name: "Response".into(),
                fields: vec![
                    ("status".into(), Value::Int(201)),
                    (
                        "headers".into(),
                        Value::Map(Arc::new(rsc_vm::map_keeping_first([(
                            Value::String(Arc::new("content-type".into())),
                            Value::String(Arc::new("application/json".into())),
                        )]))),
                    ),
                    ("body".into(), Value::String(Arc::new("{\"id\":1}".into()))),
                ],
            }))),
        };
        let axum_resp = server::rsc_result_to_axum(resp_val);
        assert_eq!(axum_resp.status(), axum::http::StatusCode::CREATED);
    }

    #[test]
    fn fs_env_clock_proc_and_log_execute_real_operations() {
        let base_dir =
            std::env::temp_dir().join(format!("rsc_leafs_os_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base_dir);
        let dir_str = base_dir.to_string_lossy().replace('\\', "\\\\");

        // Ensure a known unset env var name
        let missing_var = format!("RSC_MISSING_TEST_VAR_{}", std::process::id());

        let src = format!(
            r#"
use std/fs::{{Fs}}
use std/env::{{Env}}
use std/clock::{{Clock}}
use std/proc::{{Proc, ProcOutput}}
use std/log::{{Log}}
use std/list
use std/text

pub fn verify_os_leafs() -> Result<Bool, Error> !Fs, !Env, !Clock, !Proc, !Log {{
    let tmp = Fs.temp_dir()
    assert(!tmp.is_empty())

    let root = "{dir_str}"
    let nested = "{dir_str}/sub"
    Fs.create_dir_all(nested)?
    assert(Fs.exists(nested))

    Fs.write_text("{dir_str}/b.txt", "bravo")?
    Fs.write_bytes("{dir_str}/a.bin", Bytes.from_utf8("alpha"))?
    assert_eq(Fs.read_text("{dir_str}/b.txt")?, "bravo")
    let bin = Fs.read_bytes("{dir_str}/a.bin")?
    assert_eq(bin.len(), 5)

    let entries = Fs.list_dir(root)?
    assert_eq(entries, ["a.bin", "b.txt", "sub"])

    Fs.remove("{dir_str}/b.txt")?
    assert(!Fs.exists("{dir_str}/b.txt"))
    Fs.remove(root)?
    assert(!Fs.exists(root))

    let missing = Fs.read_text("{dir_str}/does_not_exist.txt")
    assert(match missing {{ Ok(_) => false, Err(_) => true }})

    assert(Env.get("{missing_var}") == None)
    let req_err = Env.require("{missing_var}")
    assert(match req_err {{ Ok(_) => false, Err(_) => true }})
    assert(Env.args().is_empty())
    let cwd = Env.cwd()?
    assert(!cwd.is_empty())

    let t1 = Clock.unix_ms()
    let dt = Clock.now()
    Clock.sleep_ms(2)
    let t2 = Clock.unix_ms()
    assert(dt.unix() > 0)
    assert(t2 >= t1)

    let echo_res = Proc.run("echo", ["hello-rsc"])?
    assert_eq(echo_res.status, 0)
    assert(echo_res.stdout.contains("hello-rsc"))
    let echo_default = Proc.run("echo")?
    assert_eq(echo_default.status, 0)
    let bad_proc = Proc.run("rsc_definitely_nonexistent_binary_xyz")
    assert(match bad_proc {{ Ok(_) => false, Err(_) => true }})

    Log.info("leafs test")
    Log.warn("warn msg", {{ "component": "leafs" }})
    Log.error("err msg", {{ "code": "E1" }})
    Log.debug("debug msg")

    Ok(true)
}}
"#
        );

        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        let mut vm = compile_with_preamble(&src, sql_state);
        let res = vm
            .call_named("verify_os_leafs", &[])
            .expect("verify_os_leafs succeeds");
        let _ = std::fs::remove_dir_all(&base_dir);
        assert_eq!(
            res,
            Value::Result {
                is_ok: true,
                val: Box::new(Value::Bool(true)),
            }
        );

        let formatted = log::format_text_line(
            log::Level::Info,
            "started",
            &[("port".to_string(), "8080".to_string())],
        );
        assert_eq!(formatted, "[INFO] started port=8080");
    }

    #[test]
    fn deterministic_mock_clock_env_and_fs_in_test_block() {
        let src = r#"
use std/fs::{Fs}
use std/env::{Env}
use std/clock::{Clock}

fn build_banner() -> Result<String, Error> !Clock, !Env, !Fs {
    let app = Env.require("APP_NAME")?
    let ts = Clock.now().unix()
    let cfg = Fs.read_text("/etc/banner.txt")?
    Ok("${app}@${ts}:${cfg}")
}

test "mock Clock, Env, and Fs provide deterministic execution" {
    let banner = mock Clock {
        now() => DateTime.from_unix(1700000000),
        unix_ms() => 1700000000000,
        sleep_ms(_ms) => (),
    }, Env {
        get(key) => if key == "APP_NAME" { Some("rustscript") } else { None },
        require(key) => Ok("rustscript-${key}"),
    }, Fs {
        read_text(path) => Ok("loaded(${path})"),
    } in {
        build_banner()?
    }
    assert_eq(banner, "rustscript-APP_NAME@1700000000:loaded(/etc/banner.txt)")
}
"#;
        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        let mut vm = compile_with_preamble(src, sql_state);
        let outcomes = vm.run_tests();
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].passed, "failed: {:?}", outcomes[0].error);
    }

    #[test]
    fn http_sse_formatting_multiline_and_custom_fields() {
        let src = r#"
use std/http::{Http, SseEvent}

test "http::sse formats events with multi-line data, event, and id" {
    let resp = http::sse([
        SseEvent { data: "hello" },
        SseEvent { event: "tick", data: "line1\nline2", id: "42" },
    ])
    assert_eq(resp.status, 200)
    assert_eq(resp.headers["content-type"] ?? "", "text/event-stream")
    assert_eq(resp.headers["cache-control"] ?? "", "no-cache")
    assert_eq(resp.headers["connection"] ?? "", "keep-alive")
    let expected = "event: message\ndata: hello\n\nevent: tick\nid: 42\ndata: line1\ndata: line2\n\n"
    assert_eq(resp.body_text(), expected)
}
"#;
        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        let mut vm = compile_with_preamble(src, sql_state);
        let outcomes = vm.run_tests();
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].passed, "failed: {:?}", outcomes[0].error);
    }

    #[test]
    fn http_parse_multipart_and_binary_bytes_response_roundtrip() {
        let src = r#"
use std/http::{Http, Method, Request, Response, MultipartPart, Error}

pub fn handle_upload(req: Request) -> Result<Response, Error> {
    let parts = http::parse_multipart(req)?
    assert_eq(parts.len(), 2)

    let field_part = parts[0] ?? MultipartPart { name: "", data: Bytes.from_utf8("") }
    assert_eq(field_part.name, "title")
    assert(field_part.filename == None)
    assert_eq(field_part.text, "demo-upload")

    let file_part = parts[1] ?? MultipartPart { name: "", data: Bytes.from_utf8("") }
    assert_eq(file_part.name, "file")
    assert_eq(file_part.filename ?? "", "pic.png")
    assert_eq(file_part.content_type, "image/png")
    assert_eq(file_part.data.len(), 8)

    Ok(http::bytes(file_part.data, "image/png", 201))
}

test "http::parse_multipart rejects missing or invalid content-type" {
    let bad_req = Request.post("/upload", "plain")
    let res = http::parse_multipart(bad_req)
    assert(match res { Ok(_) => false, Err(_) => true })
}
"#;
        let sql_state = SqlState::in_memory().expect("in-memory sqlite");
        let mut vm = compile_with_preamble(src, sql_state);
        let outcomes = vm.run_tests();
        assert_eq!(outcomes.len(), 1);
        assert!(outcomes[0].passed, "failed: {:?}", outcomes[0].error);

        // Build multipart request with non-UTF-8 PNG magic bytes
        let png_bytes: Vec<u8> = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0xFF, 0x00];
        let boundary = "----RscTestBoundary7MA4YWxkTrZu0gW";
        let mut payload = Vec::new();
        payload.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"title\"\r\n\r\ndemo-upload\r\n"
            )
            .as_bytes(),
        );
        payload.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"pic.png\"\r\nContent-Type: image/png\r\n\r\n"
            )
            .as_bytes(),
        );
        payload.extend_from_slice(&png_bytes);
        payload.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let mut hdrs = axum::http::HeaderMap::new();
        hdrs.insert(
            "content-type",
            format!("multipart/form-data; boundary=\"{boundary}\"")
                .parse()
                .unwrap(),
        );
        let body_str = String::from_utf8_lossy(&payload).into_owned();
        let req = server::build_rsc_request(
            &axum::http::Method::POST,
            &"/upload".parse().unwrap(),
            &hdrs,
            body_str,
            payload,
            None,
        );

        let res = vm
            .call_named("handle_upload", &[req])
            .expect("handle_upload runs");
        let axum_resp = server::rsc_result_to_axum(res);
        assert_eq!(axum_resp.status(), axum::http::StatusCode::CREATED);
        assert_eq!(
            axum_resp.headers().get("content-type").unwrap(),
            "image/png"
        );

        let rt = tokio::runtime::Runtime::new().unwrap();
        let out_bytes = rt
            .block_on(axum::body::to_bytes(axum_resp.into_body(), 1024 * 1024))
            .unwrap();
        assert_eq!(out_bytes.as_ref(), png_bytes.as_slice());

        // Also verify static_file preserves binary bytes via raw_body without UTF-8 lossy corruption
        let temp_dir =
            std::env::temp_dir().join(format!("rsc_leafs_binary_static_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();
        std::fs::write(temp_dir.join("logo.png"), &png_bytes).unwrap();
        let dir_str = temp_dir.to_string_lossy().replace('\\', "\\\\");
        let static_src = format!(
            r#"
use std/http::{{Http, Request, Response}}

pub fn load_logo() -> Response !Http {{
    Http.static_file("{dir_str}", Request.get("/logo.png")) ?? http::not_found()
}}
"#
        );
        let mut static_vm = compile_with_preamble(&static_src, SqlState::in_memory().unwrap());
        let static_val = static_vm.call_named("load_logo", &[]).unwrap();
        let _ = std::fs::remove_dir_all(&temp_dir);
        let static_axum = server::rsc_result_to_axum(static_val);
        let static_body = rt
            .block_on(axum::body::to_bytes(static_axum.into_body(), 1024 * 1024))
            .unwrap();
        assert_eq!(static_body.as_ref(), png_bytes.as_slice());
    }

    #[tokio::test]
    async fn live_serve_http_async_streams_sse_and_handles_multipart_binary() {
        let src = r#"
use std/http::{Http, Method, Request, Response, SseEvent, MultipartPart, Error}

pub fn routes(req: Request) -> Result<Response, Error> {
    match (req.method, req.segments) {
        (Method::Get, ["events"]) => {
            let prefix = req.query["prefix"] ?? "n"
            Ok(http::sse_stream(fn(tick) {
                if tick >= 3 {
                    None
                } else {
                    Some(SseEvent {
                        event: "tick",
                        data: "${prefix}:${tick}",
                        id: "${tick}",
                    })
                }
            }))
        }
        (Method::Post, ["echo-bin"]) => {
            let parts = http::parse_multipart(req)?
            let file_part = parts[0] ?? MultipartPart { name: "", data: Bytes.from_utf8("") }
            Ok(http::bytes(file_part.data, file_part.content_type, 200))
        }
        _ => Ok(http::not_found("Not found")),
    }
}
"#;

        let (module, env) = checked_with_preamble(src);
        let ir = lower_module(&module, &env);
        let compiled = Arc::new(compile_program(&ir));

        let make_vm: Arc<dyn Fn() -> Result<Vm, String> + Send + Sync> = {
            let compiled = Arc::clone(&compiled);
            Arc::new(move || {
                let sql_state = SqlState::in_memory().map_err(|e| e.to_string())?;
                let mut vm = Vm::new((*compiled).clone());
                attach_std_leafs(&mut vm, sql_state);
                Ok(vm)
            })
        };

        // Bound here and handed over: a port that is probed and released can
        // be taken by another test before the server binds it.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap().to_string();
        let server_task = tokio::spawn({
            let make_vm = Arc::clone(&make_vm);
            async move { serve_http_on(listener, None, make_vm).await }
        });

        // 1. Stream live SSE events over TCP
        let url_sse = format!("http://{addr}/events?prefix=item");
        let sse_body = tokio::task::spawn_blocking(move || -> String {
            let mut resp = ureq::get(&url_sse).call().expect("SSE GET succeeds");
            assert_eq!(resp.status(), 200);
            assert_eq!(
                resp.headers()
                    .get("content-type")
                    .and_then(|value| value.to_str().ok())
                    .unwrap_or(""),
                "text/event-stream"
            );
            resp.body_mut().read_to_string().expect("read SSE stream")
        })
        .await
        .unwrap();

        assert_eq!(
            sse_body,
            "event: tick\nid: 0\ndata: item:0\n\nevent: tick\nid: 1\ndata: item:1\n\nevent: tick\nid: 2\ndata: item:2\n\n"
        );

        // 2. Multipart binary upload -> binary response roundtrip over live HTTP
        let binary_payload: Vec<u8> = vec![0x89, 0x50, 0x4E, 0x47, 0x00, 0xFF, 0xFE, 0x42];
        let boundary = "----LiveTestBoundary123";
        let mut body_bytes = Vec::new();
        body_bytes.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"blob\"; filename=\"data.bin\"\r\nContent-Type: application/octet-stream\r\n\r\n"
            )
            .as_bytes(),
        );
        body_bytes.extend_from_slice(&binary_payload);
        body_bytes.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let url_bin = format!("http://{addr}/echo-bin");
        let (status, ctype, returned_bytes) = tokio::task::spawn_blocking(move || {
            let resp = ureq::post(&url_bin)
                .header(
                    "Content-Type",
                    &format!("multipart/form-data; boundary={boundary}"),
                )
                .send(&body_bytes)
                .expect("multipart POST succeeds");
            let status = resp.status();
            let ctype = resp
                .headers()
                .get("content-type")
                .and_then(|value| value.to_str().ok())
                .unwrap_or("")
                .to_string();
            let mut out = Vec::new();
            std::io::Read::read_to_end(&mut resp.into_body().into_reader(), &mut out).unwrap();
            (status, ctype, out)
        })
        .await
        .unwrap();

        assert_eq!(status, 200);
        assert_eq!(ctype, "application/octet-stream");
        assert_eq!(returned_bytes, binary_payload);

        server_task.abort();
    }
}

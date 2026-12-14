//! Frozen `.rsx` capability & type contracts for RustScript standard Leafs
//! (`std/sql`, `std/http`, `std/json`, `std/crypto`, `std/fs`, `std/env`,
//! `std/clock`, `std/proc`, `std/log`).
//!
//! Used both by `rsc doc` to inspect standard Leaf APIs and by the compiler
//! pipeline (`preamble_for_imports`) to inject deduplicated declarations for
//! `use std/*::{...}` imports.

use rsc_diagnostics::Diagnostic;
use rsc_parser::ast::{Item, Module, UseDecl};
use rsc_parser::{NOT_AN_IMPORT_HELP, not_an_import_message, parse_source};

/// The standard `Error` and its kind, which every contract that returns it
/// starts with and the preamble declares once for all modules.
pub const ERROR_DECL: &str = r#"pub enum ErrorKind {
    Invalid,
    NotFound,
    Conflict,
    Internal,
}

pub struct Error {
    pub message: String,
    pub kind: ErrorKind = ErrorKind::Internal,
    pub cause: Error? = None,
}"#;

/// How a client checks a TLS server: declared alike by `std/http`,
/// `std/net` and `std/mail`, and once in a preamble that has several.
pub const TLS_DECL: &str = r#"// The oldest TLS version a client takes.
pub enum TlsVersion {
    Tls12,
    Tls13,
}

// How `Http.send`, `Net.connect` and `Mail.send` check the server they
// connect to over TLS. Certificates and the key are PEM text.
// `root_certificates` are trusted in place of the built-in roots when
// given; `client_certificate` with `client_key` proves the client to a
// server that asks; a server that offers no TLS version from `min_version`
// up is refused; `insecure_accept_any_certificate` checks nothing, for a
// test server only.
pub struct Tls {
    pub root_certificates: String = "",
    pub client_certificate: String = "",
    pub client_key: String = "",
    pub insecure_accept_any_certificate: Bool = false,
    pub min_version: TlsVersion = TlsVersion::Tls12,
}"#;

/// What the compiler injects for a module: its contract without the `use`
/// line and the `Error` declaration the preamble adds once for all modules.
fn body_of(contract: &'static str) -> &'static str {
    let contract = contract
        .strip_prefix("use std/text\n\n")
        .unwrap_or(contract);
    let contract = contract
        .strip_prefix(ERROR_DECL)
        .map_or(contract, |rest| rest.trim_start());
    contract.trim_end()
}

/// The types the `std/json` contract declares after its functions, which
/// are built into the compiler and so are not part of the preamble.
fn types_of_json_contract() -> &'static str {
    let body = body_of(JSON_CONTRACT);
    let start = body.find("\npub enum ").map_or(0, |at| at + 1);
    body[start..].trim_end()
}

/// The standard modules whose contracts declare `Error`: what they return
/// when something goes wrong is that one type.
pub const STD_MODULES_WITH_ERROR: &[&str] = &[
    "std/sql",
    "std/http",
    "std/json",
    "std/crypto",
    "std/fs",
    "std/env",
    "std/proc",
    "std/url",
    "std/encoding",
    "std/path",
    "std/regex",
    "std/xml",
    "std/net",
    "std/mail",
    "std/image",
    "std/template",
    "std/errors",
];

const SQL_CONTRACT: &str = include_str!("contracts/std_sql.rsx");

const HTTP_CONTRACT: &str = include_str!("contracts/std_http.rsx");

const CRYPTO_CONTRACT: &str = include_str!("contracts/std_crypto.rsx");

const JSON_CONTRACT: &str = include_str!("contracts/std_json.rsx");

const FS_CONTRACT: &str = include_str!("contracts/std_fs.rsx");

const ENV_CONTRACT: &str = include_str!("contracts/std_env.rsx");

const CLOCK_CONTRACT: &str = include_str!("contracts/std_clock.rsx");

const PROC_CONTRACT: &str = include_str!("contracts/std_proc.rsx");

const LOG_CONTRACT: &str = include_str!("contracts/std_log.rsx");

const URL_CONTRACT: &str = include_str!("contracts/std_url.rsx");

const ENCODING_CONTRACT: &str = include_str!("contracts/std_encoding.rsx");

const RANDOM_CONTRACT: &str = include_str!("contracts/std_random.rsx");

const PATH_CONTRACT: &str = include_str!("contracts/std_path.rsx");

const REGEX_CONTRACT: &str = include_str!("contracts/std_regex.rsx");

const HTML_CONTRACT: &str = include_str!("contracts/std_html.rsx");

const XML_CONTRACT: &str = include_str!("contracts/std_xml.rsx");

const NET_CONTRACT: &str = include_str!("contracts/std_net.rsx");

const MAIL_CONTRACT: &str = include_str!("contracts/std_mail.rsx");

const STATE_CONTRACT: &str = include_str!("contracts/std_state.rsx");

const IMAGE_CONTRACT: &str = include_str!("contracts/std_image.rsx");

const TEMPLATE_CONTRACT: &str = include_str!("contracts/std_template.rsx");
const ERRORS_CONTRACT: &str = include_str!("contracts/std_errors.rsx");

/// The constants, `Float` methods and functions `std/math` adds.
const MATH_CONTRACT: &str = include_str!("contracts/std_math.rsx");

/// The methods `std/list` adds; the VM tests read the same file.
const LIST_CONTRACT: &str = include_str!("contracts/std_list.rsx");

/// The methods `std/map` adds; the VM tests read the same file.
const MAP_CONTRACT: &str = include_str!("contracts/std_map.rsx");

/// The methods `std/text` adds; the VM tests read the same file.
const TEXT_CONTRACT: &str = include_str!("contracts/std_text.rsx");

/// What tells [`crate::parse_std_preamble`] which module a function of the
/// preamble belongs to: several modules have a function of the same name
/// (`is_empty`), so the name alone does not say.
pub(crate) const SECTION_MARKER: &str = "// std/";

const STD_LEAFS: &[&str] = &[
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
];

/// Returns the list of standard Capability Leaf module paths.
pub fn list_std_leafs() -> &'static [&'static str] {
    STD_LEAFS
}

/// Returns the canonical `.rsx` contract for a standard Leaf module path.
pub fn leaf_contract(module_path: &str) -> Option<&'static str> {
    match module_path {
        "std/sql" => Some(SQL_CONTRACT),
        "std/http" => Some(HTTP_CONTRACT),
        "std/crypto" => Some(CRYPTO_CONTRACT),
        "std/json" => Some(JSON_CONTRACT),
        "std/fs" => Some(FS_CONTRACT),
        "std/env" => Some(ENV_CONTRACT),
        "std/clock" => Some(CLOCK_CONTRACT),
        "std/proc" => Some(PROC_CONTRACT),
        "std/log" => Some(LOG_CONTRACT),
        "std/list" => Some(LIST_CONTRACT),
        "std/map" => Some(MAP_CONTRACT),
        "std/text" => Some(TEXT_CONTRACT),
        "std/url" => Some(URL_CONTRACT),
        "std/encoding" => Some(ENCODING_CONTRACT),
        "std/math" => Some(MATH_CONTRACT),
        "std/random" => Some(RANDOM_CONTRACT),
        "std/path" => Some(PATH_CONTRACT),
        "std/regex" => Some(REGEX_CONTRACT),
        "std/html" => Some(HTML_CONTRACT),
        "std/xml" => Some(XML_CONTRACT),
        "std/net" => Some(NET_CONTRACT),
        "std/mail" => Some(MAIL_CONTRACT),
        "std/state" => Some(STATE_CONTRACT),
        "std/image" => Some(IMAGE_CONTRACT),
        "std/template" => Some(TEMPLATE_CONTRACT),
        "std/errors" => Some(ERRORS_CONTRACT),
        _ => None,
    }
}

/// One error for every `use` line of `module` that imports neither a
/// standard module nor one of `packages` (the names under `[dependencies]`
/// of the package the file belongs to; none for a single file). Without
/// this a line such as `use std::fmt;` would pass and do nothing.
pub fn check_imports(module: &Module, packages: &[String]) -> Vec<Diagnostic> {
    module
        .items
        .iter()
        .flat_map(|item| {
            let Item::Use(import) = item else {
                return Vec::new();
            };
            let path = import.path.join("/");
            if let Some(contract) = leaf_contract(&path) {
                let (contract_module, _) = parse_source(0, contract);
                let functions: Vec<&str> = contract_module
                    .items
                    .iter()
                    .filter_map(|item| match item {
                        Item::FnSig(sig) => Some(sig.name.as_str()),
                        _ => None,
                    })
                    .collect();
                let mut exports: Vec<Export> = exports_of(&contract_module.items)
                    .into_iter()
                    .filter(|(name, _)| !functions.contains(&name.as_str()))
                    .collect();
                if path == "std/json" {
                    // The type of a JSON value is built in and belongs to this module.
                    exports.push(("Json".to_string(), true));
                }
                return imported_name_errors(
                    import,
                    &format!("`{path}`"),
                    &path,
                    &exports,
                    &functions,
                );
            }
            let is_package = matches!(import.path.as_slice(), [name] if packages.contains(name));
            if is_package {
                return Vec::new();
            }

            let imported_name = import.symbols.last().map(String::as_str);
            let built_in_message = not_an_import_message(imported_name);
            let (message, help) = if built_in_message != not_an_import_message(None)
                || import.path == ["std"]
            {
                (built_in_message, NOT_AN_IMPORT_HELP.to_string())
            } else if path == "std/archive" {
                (
                    format!("`{path}` is not a standard module: it is the official leaf `archive`"),
                    "add the leaf `archive` from `leafs/` of the RustScript repository to `[dependencies]` in `rsc.toml` and write `use archive::{Compression, Entry, Error}`".to_string(),
                )
            } else if import.path.first().is_some_and(|first| first == "std") {
                (
                    format!("`{path}` is not a standard module"),
                    "the standard modules are `std/sql`, `std/http`, `std/json`, `std/crypto`, `std/fs`, `std/env`, `std/clock`, `std/proc`, `std/log`, `std/list`, `std/map`, `std/text`, `std/url`, `std/encoding`, `std/math`, `std/random`, `std/path`, `std/regex`, `std/html`, `std/xml`, `std/net`, `std/mail`, `std/state`, `std/image`, `std/template` and `std/errors`; built-in types and functions need no import".to_string(),
                )
            } else {
                (
                    format!(
                        "`{path}` is neither a standard module nor a package this project declares"
                    ),
                    format!(
                        "{NOT_AN_IMPORT_HELP}; a package is imported by the name it has under `[dependencies]` in `rsc.toml`"
                    ),
                )
            };
            vec![Diagnostic::error("imports", message, import.span).with_help(help)]
        })
        .collect()
}

/// The public types and capabilities of every standard module, each with
/// the module that declares it and whether it is a capability. A name
/// several modules share (`Error`) is listed once per module.
pub fn std_exports() -> Vec<(String, &'static str, bool)> {
    let mut found = Vec::new();
    for &path in STD_LEAFS {
        let Some(contract) = leaf_contract(path) else {
            continue;
        };
        let (contract_module, _) = parse_source(0, contract);
        let functions: Vec<&str> = contract_module
            .items
            .iter()
            .filter_map(|item| match item {
                Item::FnSig(sig) => Some(sig.name.as_str()),
                _ => None,
            })
            .collect();
        for item in &contract_module.items {
            let (name, is_pub, is_capability) = match item {
                Item::Struct(decl) => (&decl.name, decl.is_pub, false),
                Item::Enum(decl) => (&decl.name, decl.is_pub, false),
                Item::Interface(decl) => (&decl.name, decl.is_pub, false),
                Item::Capability(decl) => (&decl.name, decl.is_pub, true),
                _ => continue,
            };
            if is_pub && !functions.contains(&name.as_str()) {
                found.push((name.clone(), path, is_capability));
            }
        }
        if path == "std/json" {
            found.push(("Json".to_string(), path, false));
        }
    }
    found
}

/// A top-level name of a module or package, and whether it is `pub`.
pub type Export = (String, bool);

/// What `items` declare at the top level: types, interfaces, capabilities
/// and functions.
pub fn exports_of(items: &[Item]) -> Vec<Export> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Struct(decl) => Some((decl.name.clone(), decl.is_pub)),
            Item::Enum(decl) => Some((decl.name.clone(), decl.is_pub)),
            Item::Interface(decl) => Some((decl.name.clone(), decl.is_pub)),
            Item::Capability(decl) => Some((decl.name.clone(), decl.is_pub)),
            Item::Fn(decl) => Some((decl.sig.name.clone(), decl.sig.is_pub)),
            Item::FnSig(sig) => Some((sig.name.clone(), sig.is_pub)),
            Item::Use(_) | Item::Impl(_) | Item::Const(_) | Item::Test(_) => None,
        })
        .collect()
}

/// `owner` is how a message names the source of the import (`` `std/sql` ``,
/// ``package `tags` ``), `path` how a `use` line writes it.
fn imported_name_errors(
    import: &UseDecl,
    owner: &str,
    path: &str,
    exports: &[Export],
    functions: &[&str],
) -> Vec<Diagnostic> {
    let mut public: Vec<&str> = exports
        .iter()
        .filter(|(_, is_pub)| *is_pub)
        .map(|(name, _)| name.as_str())
        .collect();
    public.sort_unstable();
    public.dedup();
    let has = match public.as_slice() {
        [] => format!("`{path}` has no types or capabilities to import by name"),
        [only] => format!("`{path}` has `{only}`"),
        [rest @ .., last] => format!(
            "`{path}` has {} and `{last}`",
            rest.iter()
                .map(|name| format!("`{name}`"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };

    import
        .symbols
        .iter()
        .filter(|symbol| !public.contains(&symbol.as_str()))
        .map(|symbol| {
            let is_private = exports.iter().any(|(name, _)| name == symbol);
            let built_in_message = not_an_import_message(Some(symbol));
            let (message, help) = if functions.contains(&symbol.as_str()) {
                let qualifier = path.rsplit('/').next().unwrap_or(path);
                let kept: Vec<&str> = import
                    .symbols
                    .iter()
                    .map(String::as_str)
                    .filter(|name| !functions.contains(name))
                    .collect();
                let use_line = if kept.is_empty() {
                    format!("use {path}")
                } else {
                    format!("use {path}::{{{}}}", kept.join(", "))
                };
                (
                    format!("`{symbol}` is a function: a function is not imported by name"),
                    format!(
                        "call it through its module: `{use_line}` and then `{qualifier}::{symbol}(...)`; the braces of a `use` line hold types and capabilities, never functions"
                    ),
                )
            } else if is_private {
                (
                    format!("`{symbol}` is private to {owner}"),
                    format!(
                        "only `pub` items are imported: {has}; to import `{symbol}`, declare it `pub` in the package"
                    ),
                )
            } else if built_in_message != not_an_import_message(None) {
                (
                    built_in_message,
                    format!(
                        "remove `{symbol}` from the `use` line: built-in types are always available"
                    ),
                )
            } else if public.is_empty() {
                (format!("{owner} has no item `{symbol}`"), has.clone())
            } else {
                (
                    format!("{owner} has no item `{symbol}`"),
                    format!("{has}: `use {path}::{{{}}}`", public.join(", ")),
                )
            };
            Diagnostic::error("imports", message, import.span).with_help(help)
        })
        .collect()
}

/// Inspects `use` declarations in `module` and returns deduplicated `.rsx` preamble source
/// for any imported `std/*` Leafs so shared types like `Error` are never declared twice.
pub fn preamble_for_imports(module: &Module) -> String {
    let mut need_sql = false;
    let mut need_http = false;
    let mut need_crypto = false;
    let mut need_fs = false;
    let mut need_env = false;
    let mut need_clock = false;
    let mut need_proc = false;
    let mut need_log = false;
    let mut need_list = false;
    let mut need_map = false;
    let mut need_text = false;
    let mut need_json = false;
    let mut need_url = false;
    let mut need_encoding = false;
    let mut need_math = false;
    let mut need_random = false;
    let mut need_path = false;
    let mut need_regex = false;
    let mut need_html = false;
    let mut need_xml = false;
    let mut need_net = false;
    let mut need_mail = false;
    let mut need_state = false;
    let mut need_image = false;
    let mut need_template = false;
    let mut need_errors = false;
    let mut need_error = false;

    let user_declares_error = module.items.iter().any(|item| match item {
        Item::Struct(s) => s.name == "Error",
        Item::Enum(e) => e.name == "Error",
        _ => false,
    });

    for item in &module.items {
        if let Item::Use(u) = item {
            need_error |= STD_MODULES_WITH_ERROR.contains(&u.path.join("/").as_str());
            match u.path.join("/").as_str() {
                "std/sql" => need_sql = true,
                "std/http" => {
                    need_http = true;
                    // The bodies of its `Request` methods split and test texts.
                    need_text = true;
                }
                "std/crypto" => need_crypto = true,
                "std/fs" => need_fs = true,
                "std/env" => need_env = true,
                "std/clock" => need_clock = true,
                "std/proc" => need_proc = true,
                "std/log" => need_log = true,
                "std/list" => need_list = true,
                "std/map" => need_map = true,
                "std/text" => need_text = true,
                "std/url" => need_url = true,
                "std/encoding" => need_encoding = true,
                "std/math" => need_math = true,
                "std/random" => need_random = true,
                "std/path" => need_path = true,
                "std/regex" => need_regex = true,
                "std/html" => need_html = true,
                "std/xml" => need_xml = true,
                "std/net" => need_net = true,
                "std/mail" => need_mail = true,
                "std/state" => need_state = true,
                "std/image" => need_image = true,
                "std/template" => need_template = true,
                "std/errors" => need_errors = true,
                // `json::encode`, `json::decode` and `json::parse` are built directly into
                // the typechecker, IR, and VM: only the types are declared.
                "std/json" => need_json = true,
                _ => {}
            }
        }
    }

    let mut sections: Vec<&'static str> = Vec::new();
    let mut marked: Vec<String> = Vec::new();
    if need_error && !user_declares_error {
        sections.push(ERROR_DECL);
    }
    if need_sql {
        sections.push(body_of(SQL_CONTRACT));
    }
    if need_http {
        sections.push(body_of(HTTP_CONTRACT));
    }
    if need_crypto {
        sections.push(body_of(CRYPTO_CONTRACT));
    }
    if need_fs {
        sections.push(body_of(FS_CONTRACT));
    }
    if need_env {
        sections.push(body_of(ENV_CONTRACT));
    }
    if need_clock {
        sections.push(body_of(CLOCK_CONTRACT));
    }
    if need_proc {
        sections.push(body_of(PROC_CONTRACT));
    }
    if need_log {
        sections.push(body_of(LOG_CONTRACT));
    }
    if need_random {
        sections.push(body_of(RANDOM_CONTRACT));
    }
    if need_json {
        sections.push(types_of_json_contract());
    }

    // `Tls` is declared once: by `std/http` when it is imported, else by
    // `std/net`, else by `std/mail`.
    let without_tls = |body: &str, declared: bool| {
        if declared {
            body.replacen(TLS_DECL, "", 1)
        } else {
            body.to_string()
        }
    };
    let net_body = without_tls(body_of(NET_CONTRACT), need_http);
    let mail_body = without_tls(body_of(MAIL_CONTRACT), need_http || need_net);

    // `url::parse` shares its name with `json::parse`, so its section is
    // marked like those of the modules that extend built-in types.
    for (needed, path, contract) in [
        (need_list, "std/list", LIST_CONTRACT),
        (need_map, "std/map", MAP_CONTRACT),
        (need_text, "std/text", TEXT_CONTRACT),
        (need_url, "std/url", body_of(URL_CONTRACT)),
        (need_encoding, "std/encoding", body_of(ENCODING_CONTRACT)),
        (need_math, "std/math", MATH_CONTRACT),
        (need_path, "std/path", body_of(PATH_CONTRACT)),
        (need_regex, "std/regex", body_of(REGEX_CONTRACT)),
        (need_html, "std/html", body_of(HTML_CONTRACT)),
        (need_xml, "std/xml", body_of(XML_CONTRACT)),
        (need_net, "std/net", net_body.as_str()),
        (need_mail, "std/mail", mail_body.as_str()),
        (need_state, "std/state", body_of(STATE_CONTRACT)),
        (need_image, "std/image", body_of(IMAGE_CONTRACT)),
        (need_template, "std/template", body_of(TEMPLATE_CONTRACT)),
        (need_errors, "std/errors", body_of(ERRORS_CONTRACT)),
    ] {
        if needed {
            marked.push(format!("{SECTION_MARKER}{}\n{contract}", &path[4..]));
        }
    }

    let mut sections: Vec<String> = sections.iter().map(|section| section.to_string()).collect();
    sections.extend(marked);
    if sections.is_empty() {
        String::new()
    } else {
        let mut out = sections.join("\n\n");
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_of_a_contract_has_neither_the_use_line_nor_the_error_declaration() {
        let bodies = STD_MODULES_WITH_ERROR
            .iter()
            .filter_map(|path| leaf_contract(path))
            .map(body_of)
            .map(|body| body.starts_with("use ") || body.contains("pub struct Error"))
            .collect::<Vec<_>>();

        assert_eq!(bodies, [false; 17]);
    }

    #[test]
    fn http_net_and_mail_declare_tls_alike() {
        let declare = [HTTP_CONTRACT, NET_CONTRACT, MAIL_CONTRACT]
            .map(|contract| contract.contains(TLS_DECL));

        assert_eq!(declare, [true, true, true]);
    }

    #[test]
    fn tls_is_declared_once_for_every_mix_of_http_net_and_mail() {
        let mixes = [
            "use std/mail",
            "use std/http\nuse std/mail",
            "use std/net\nuse std/mail",
            "use std/http\nuse std/net",
            "use std/http\nuse std/net\nuse std/mail",
        ];
        let counts = mixes.map(|imports| {
            let (module, _) = parse_source(0, imports);
            let preamble = preamble_for_imports(&module);
            (
                preamble.matches("pub struct Tls {").count(),
                preamble.matches("pub enum TlsVersion {").count(),
            )
        });

        assert_eq!(counts, [(1, 1); 5]);
    }

    #[test]
    fn json_preamble_declares_only_its_types() {
        let (module, diagnostics) = parse_source(0, types_of_json_contract());
        let names: Vec<&str> = module
            .items
            .iter()
            .map(|item| match item {
                Item::Enum(decl) => decl.name.as_str(),
                _ => "not a type",
            })
            .collect();

        assert_eq!((names, diagnostics.len()), (vec!["Patch"], 0));
    }

    #[test]
    fn body_of_a_contract_is_what_the_contract_ends_with() {
        let ends = [SQL_CONTRACT, HTTP_CONTRACT, ENV_CONTRACT, LOG_CONTRACT]
            .map(|contract| contract.trim_end().ends_with(body_of(contract)));

        assert_eq!(ends, [true; 4]);
    }
}

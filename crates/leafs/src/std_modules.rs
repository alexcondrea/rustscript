//! The functions of the standard modules: `http::json(...)`,
//! `crypto::hash(...)`, `json::decode<T>(...)`.
//!
//! A standard module declares two kinds of things. What touches the outside
//! world is a method of its capability (`Http.get`, `Sql.query`) and its
//! caller says `!Http`. What has no effect is a function of the module and is
//! called through it with `::`, like a function of any other module.
//!
//! The type checker, the IR and the VM reach the functions of a module as the
//! methods of one name that cannot be written in source (see
//! [`std_functions_name`]). [`resolve_std_calls`] runs on a file between
//! parser and type checker: it rewrites each `http::json(...)` to that form
//! and reports the spellings that are not the one way to call a function.

use std::collections::HashSet;
use std::sync::OnceLock;

use rsc_diagnostics::{Diagnostic, MODULE_SEPARATOR, REPORTED_EXPR, Span, std_functions_name};
use rsc_parser::ast::{
    Block, CallArg, CapabilityDecl, ClosureParam, Expr, FnSig, Item, Module, TypeExpr,
};
use rsc_parser::parse_source;
use rsc_parser::visit::for_each_expr_mut;

use crate::std_contracts::{SECTION_MARKER, leaf_contract, list_std_leafs};

/// What a standard module declares, read from its contract.
pub struct StdModule {
    /// `std/http`
    pub path: &'static str,
    /// `http`: what a file writes before `::`.
    pub qualifier: &'static str,
    /// The functions of the module, which have no effect.
    pub functions: Vec<FnSig>,
    /// Its capabilities, each with the names of its methods.
    pub capabilities: Vec<(String, Vec<String>)>,
    /// The methods it adds to built-in types, each with the type.
    pub extensions: Vec<(String, String)>,
    /// Its constants, read as `math::PI`.
    pub consts: Vec<String>,
}

impl StdModule {
    fn function(&self, name: &str) -> Option<&FnSig> {
        self.functions.iter().find(|sig| sig.name == name)
    }

    fn function_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.functions.iter().map(|sig| sig.name.as_str()).collect();
        names.sort_unstable();
        names
    }

    fn capability_of(&self, method: &str) -> Option<&str> {
        self.capabilities
            .iter()
            .find(|(_, methods)| methods.iter().any(|name| name == method))
            .map(|(capability, _)| capability.as_str())
    }

    /// How the functions of the module were called before they moved out of
    /// the capability: `Http.json(...)`, `Json.encode(...)`.
    fn former_receiver(&self) -> String {
        let mut letters = self.qualifier.chars();
        match letters.next() {
            Some(first) => first.to_uppercase().chain(letters).collect(),
            None => String::new(),
        }
    }
}

/// The methods the standard modules add to built-in types, as `(module,
/// type, method)`.
pub fn std_extension_methods() -> Vec<(String, String, String)> {
    let mut methods: Vec<(String, String, String)> = std_modules()
        .iter()
        .flat_map(|module| {
            module.extensions.iter().map(|(type_name, method)| {
                (module.path.to_string(), type_name.clone(), method.clone())
            })
        })
        .collect();
    methods.dedup();
    methods
}

/// The standard modules in the order of [`list_std_leafs`].
pub fn std_modules() -> &'static [StdModule] {
    static MODULES: OnceLock<Vec<StdModule>> = OnceLock::new();
    MODULES.get_or_init(|| {
        list_std_leafs()
            .iter()
            .map(|path| {
                let contract = leaf_contract(path).unwrap_or_default();
                let (module, _) = parse_source(0, contract);
                let mut functions = Vec::new();
                let mut capabilities = Vec::new();
                let mut extensions = Vec::new();
                let mut consts = Vec::new();
                for item in module.items {
                    match item {
                        Item::Const(decl) => consts.push(decl.name),
                        Item::Impl(decl) => extensions.extend(
                            decl.native
                                .iter()
                                .map(|sig| sig.name.clone())
                                .chain(decl.methods.iter().map(|method| method.sig.name.clone()))
                                .map(|method| (decl.target.clone(), method)),
                        ),
                        Item::FnSig(sig) => functions.push(sig),
                        Item::Capability(capability) => capabilities.push((
                            capability.name,
                            capability
                                .methods
                                .into_iter()
                                .map(|method| method.name)
                                .collect(),
                        )),
                        _ => {}
                    }
                }
                StdModule {
                    path,
                    qualifier: path.rsplit('/').next().unwrap_or(path),
                    functions,
                    capabilities,
                    extensions,
                    consts,
                }
            })
            .collect()
    })
}

fn std_module(qualifier: &str) -> Option<&'static StdModule> {
    std_modules()
        .iter()
        .find(|module| module.qualifier == qualifier)
}

/// The standard module with the functions that were once called on
/// `receiver` (`Http`, `Crypto`, `Json`).
fn module_of_former_receiver(receiver: &str) -> Option<&'static StdModule> {
    std_modules()
        .iter()
        .find(|module| !module.functions.is_empty() && module.former_receiver() == receiver)
}

/// The qualifiers of the standard modules that have functions.
pub fn std_function_qualifiers() -> Vec<&'static str> {
    std_modules()
        .iter()
        .filter(|module| !module.functions.is_empty())
        .map(|module| module.qualifier)
        .collect()
}

/// Parses the declarations that [`crate::preamble_for_imports`] returned and
/// turns them into what the type checker works on: the functions of a module
/// become the methods of its internal name, and the calls among the
/// declarations themselves are rewritten like those of a program.
pub fn parse_std_preamble(file_id: u32, src: &str) -> (Module, Vec<Diagnostic>) {
    let (mut module, diagnostics) = parse_source(file_id, src);
    let mut declared: Vec<(&'static StdModule, Vec<FnSig>)> = Vec::new();
    let mut items = Vec::with_capacity(module.items.len());
    let sections = section_owners(src);

    for item in std::mem::take(&mut module.items) {
        if let Item::Const(mut decl) = item {
            if let Some((_, owner)) = sections
                .iter()
                .rev()
                .find(|(start, _)| *start <= decl.span.start as usize)
                && owner.consts.contains(&decl.name)
            {
                decl.name = std_const_name(owner.qualifier, &decl.name);
            }
            items.push(Item::Const(decl));
            continue;
        }
        if let Item::Impl(mut decl) = item {
            if let Some((_, owner)) = sections
                .iter()
                .rev()
                .find(|(start, _)| *start <= decl.span.start as usize)
            {
                decl.module = owner.path.to_string();
            }
            items.push(Item::Impl(decl));
            continue;
        }
        let Item::FnSig(sig) = item else {
            items.push(item);
            continue;
        };
        let by_section = sections
            .iter()
            .rev()
            .find(|(start, _)| *start <= sig.span.start as usize)
            .and_then(|(_, module)| module.function(&sig.name).map(|_| *module));
        let Some(owner) = by_section.or_else(|| {
            std_modules()
                .iter()
                .find(|module| module.function(&sig.name).is_some())
        }) else {
            items.push(Item::FnSig(sig));
            continue;
        };
        let method = FnSig {
            is_pub: false,
            ..sig
        };
        match declared
            .iter_mut()
            .find(|(module, _)| module.path == owner.path)
        {
            Some((_, methods)) => methods.push(method),
            None => declared.push((owner, vec![method])),
        }
    }
    for (owner, methods) in declared {
        items.push(Item::Capability(CapabilityDecl {
            is_pub: false,
            name: std_functions_name(owner.qualifier),
            methods,
            span: module.span,
        }));
    }

    let mut pass = Pass {
        imported: std_modules()
            .iter()
            .map(|module| module.qualifier)
            .collect(),
        declared: HashSet::new(),
        is_other_module: &|_| false,
        reported_unimported: HashSet::new(),
        diagnostics: Vec::new(),
    };
    for item in &mut items {
        for_each_expr_mut(item, &mut |expr| pass.visit(expr));
    }
    module.items = items;
    (module, diagnostics)
}

/// Where each section of a preamble starts that a `// std/<module>` line
/// marks, with the module it holds the functions of.
fn section_owners(src: &str) -> Vec<(usize, &'static StdModule)> {
    let mut owners = Vec::new();
    let mut offset = 0;
    for line in src.split_inclusive('\n') {
        if let Some(qualifier) = line.trim_end().strip_prefix(SECTION_MARKER)
            && let Some(module) = std_module(qualifier)
        {
            owners.push((offset, module));
        }
        offset += line.len();
    }
    owners
}

/// Rewrites the calls of standard module functions in one file and reports
/// what is not the one way to call them. `is_other_module` says whether a
/// name means something of the project in this file, which the pass then
/// leaves alone: before `::` a module of the project or of a package, before
/// `.` a capability or type that the project declares or a leaf provides.
pub fn resolve_std_calls(
    module: &mut Module,
    is_other_module: &dyn Fn(&str) -> bool,
) -> Vec<Diagnostic> {
    let imported = module
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Use(import) => match import.path.as_slice() {
                [std, qualifier] if std == "std" => {
                    std_module(qualifier).map(|module| module.qualifier)
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    let declared = module
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Capability(decl) => Some(decl.name.clone()),
            Item::Struct(decl) => Some(decl.name.clone()),
            Item::Enum(decl) => Some(decl.name.clone()),
            Item::Interface(decl) => Some(decl.name.clone()),
            _ => None,
        })
        .collect();
    let mut pass = Pass {
        imported,
        declared,
        is_other_module,
        reported_unimported: HashSet::new(),
        diagnostics: Vec::new(),
    };
    for item in &mut module.items {
        for_each_expr_mut(item, &mut |expr| pass.visit(expr));
    }
    pass.diagnostics
}

struct Pass<'a> {
    imported: HashSet<&'static str>,
    /// The capabilities and types that the file declares itself: a program
    /// may have a `capability Crypto` of its own.
    declared: HashSet<String>,
    is_other_module: &'a dyn Fn(&str) -> bool,
    reported_unimported: HashSet<&'static str>,
    diagnostics: Vec<Diagnostic>,
}

impl Pass<'_> {
    /// The standard module that `qualifier::` means in this file.
    fn module_called(&self, qualifier: &str) -> Option<&'static StdModule> {
        let module = std_module(qualifier)?;
        (!(self.is_other_module)(qualifier)).then_some(module)
    }

    /// The standard module whose functions were once called on `receiver`,
    /// unless the name means something of the program in this file.
    fn former_receiver(&self, receiver: &str) -> Option<&'static StdModule> {
        if self.declared.contains(receiver) || (self.is_other_module)(receiver) {
            return None;
        }
        module_of_former_receiver(receiver)
    }

    fn is_imported(&self, module: &StdModule) -> bool {
        self.imported.contains(module.qualifier)
    }

    fn report(&mut self, message: String, span: Span, help: String) {
        self.diagnostics
            .push(Diagnostic::error("modules", message, span).with_help(help));
    }

    fn report_unimported(&mut self, module: &'static StdModule, written: &str, span: Span) {
        if self.is_imported(module) || !self.reported_unimported.insert(module.qualifier) {
            return;
        }
        self.report(
            format!("module `{}` is not imported in this file", module.path),
            span,
            format!(
                "add `use {}` at the top of the file; `{written}(...)` then calls the function",
                module.path
            ),
        );
    }

    fn report_unimported_const(&mut self, module: &'static StdModule, written: &str, span: Span) {
        if self.is_imported(module) || !self.reported_unimported.insert(module.qualifier) {
            return;
        }
        self.report(
            format!("module `{}` is not imported in this file", module.path),
            span,
            format!(
                "add `use {}` at the top of the file; `{written}` then names the constant",
                module.path
            ),
        );
    }

    fn visit(&mut self, expr: &mut Expr) {
        match expr {
            Expr::Call {
                callee,
                type_args,
                args,
                span,
            } => {
                let Expr::Path(segments, _) = callee.as_ref() else {
                    return;
                };
                let [qualifier, name] = segments.as_slice() else {
                    return;
                };
                let Some(module) = self.module_called(qualifier) else {
                    return;
                };
                let (name, span) = (name.clone(), *span);
                if module.qualifier == "regex"
                    && name == "parse"
                    && let Some(Expr::String(pattern, pattern_span)) =
                        args.first().map(|arg| &arg.value)
                    && let Some(message) = crate::regexp::pattern_error(pattern)
                {
                    let help = if message.ends_with("not supported") {
                        "a pattern has no `\\p{...}` classes, look-around, back references or class intersection and difference, and `\\w`, `\\d`, `\\s`, `\\b` and `(?i)` are ASCII only; write the characters out, as in `[a-zA-Zà-ÿ]`"
                    } else {
                        "a `\\` in a pattern is written `\\\\` in a string literal, as in `\"\\\\d+\"`; `regex::escape(text)` makes text a pattern that matches itself"
                    };
                    self.diagnostics
                        .push(Diagnostic::error("modules", message, *pattern_span).with_help(help));
                }
                let (type_args, args) = (std::mem::take(type_args), std::mem::take(args));
                *expr = self.module_call(module, &name, type_args, args, span);
            }
            Expr::Path(segments, span) => {
                let [qualifier, name] = segments.as_slice() else {
                    return;
                };
                let Some(module) = self.module_called(qualifier) else {
                    return;
                };
                if module.consts.contains(name) {
                    let span = *span;
                    *expr = if self.is_imported(module) {
                        Expr::Ident(std_const_name(module.qualifier, name), span)
                    } else {
                        self.report_unimported_const(module, &format!("{qualifier}::{name}"), span);
                        Expr::Ident(REPORTED_EXPR.to_string(), span)
                    };
                    return;
                }
                let Some(sig) = module.function(name) else {
                    return;
                };
                let span = *span;
                if self.is_imported(module) {
                    *expr = function_value(module, sig, span);
                } else {
                    self.report_unimported(module, &format!("{qualifier}::{name}"), span);
                    *expr = Expr::Ident(REPORTED_EXPR.to_string(), span);
                }
            }
            Expr::MethodCall {
                receiver,
                method,
                optional: false,
                type_args,
                args,
                span,
            } => {
                let Expr::Ident(written, receiver_span) = receiver.as_ref() else {
                    return;
                };
                let Some(module) = self.former_receiver(written) else {
                    return;
                };
                if module.function(method).is_none() {
                    return;
                }
                let call = format!(
                    "{}::{method}{}",
                    module.qualifier,
                    call_text(type_args, args)
                );
                let after_import = if self.is_imported(module) {
                    String::new()
                } else {
                    format!(" after `use {}`", module.path)
                };
                let message = format!(
                    "`{method}` is a function of the module `{}`, not a method of `{written}`",
                    module.path
                );
                let span = Span::new(span.file_id, receiver_span.start, span.end);
                if self.is_imported(module) {
                    **receiver = Expr::Ident(std_functions_name(module.qualifier), span);
                } else {
                    *expr = reported(std::mem::take(args), span);
                }
                self.report(
                    message,
                    span,
                    format!(
                        "write `{call}`{after_import}: a function without an effect is called through its module"
                    ),
                );
            }
            Expr::Mock {
                capability,
                arms,
                body,
                span,
            } => {
                if let Some(module) = self.module_called(capability)
                    && !module.functions.is_empty()
                {
                    let help = match module.capabilities.first() {
                        Some((own, _)) => format!(
                            "only the methods of a capability can be replaced in a test, as in `mock {own} {{ ... }} in {{ ... }}`; a function of a module is called as it is"
                        ),
                        None => "only the methods of a capability can be replaced in a test; a function of a module is called as it is".to_string(),
                    };
                    let (message, span) = (
                        format!("`{capability}` is a module, not a capability"),
                        *span,
                    );
                    let body = std::mem::replace(
                        body,
                        Block {
                            stmts: Vec::new(),
                            tail: None,
                            span,
                        },
                    );
                    *expr = Expr::Block(body);
                    self.report(message, span, help);
                    return;
                }
                let Some(module) = self.former_receiver(capability) else {
                    return;
                };
                let capability = capability.clone();
                let mut reports = Vec::new();
                arms.retain(|arm| {
                    if module.function(&arm.method).is_none() {
                        return true;
                    }
                    reports.push((arm.method.clone(), arm.span));
                    false
                });
                for (method, arm_span) in reports {
                    self.report(
                        format!(
                            "`{method}` is a function of the module `{}`, not a method of the capability `{capability}`",
                            module.path
                        ),
                        arm_span,
                        "only the methods of a capability can be replaced in a test; a function of a module is called as it is".to_string(),
                    );
                }
            }
            _ => {}
        }
    }

    /// `qualifier::name(args)`, where `qualifier` is `module` in this file.
    fn module_call(
        &mut self,
        module: &'static StdModule,
        name: &str,
        type_args: Vec<TypeExpr>,
        args: Vec<CallArg>,
        span: Span,
    ) -> Expr {
        let written = format!("{}::{name}", module.qualifier);
        if module.function(name).is_some() {
            if !self.is_imported(module) {
                self.report_unimported(module, &written, span);
                return reported(args, span);
            }
            return Expr::MethodCall {
                receiver: Box::new(Expr::Ident(std_functions_name(module.qualifier), span)),
                method: name.to_string(),
                optional: false,
                type_args,
                args,
                span,
            };
        }

        if let Some(capability) = module.capability_of(name) {
            self.report(
                format!(
                    "`{name}` is a method of the capability `{capability}`, not a function of the module `{}`",
                    module.path
                ),
                span,
                format!(
                    "write `{capability}.{name}{}`: what touches the outside world is called on its capability",
                    call_text(&type_args, &args)
                ),
            );
            return reported(args, span);
        }

        if let Some((replacement, help)) = replaced_function(module.path, name) {
            self.report(
                format!(
                    "`{}::{name}` was replaced by `{}::{replacement}`",
                    module.qualifier, module.qualifier
                ),
                span,
                help.to_string(),
            );
            return reported(args, span);
        }

        if let Some(leaf) = moved_function(module.path, name) {
            self.report(
                format!(
                    "`{}::{name}` is in the official leaf `{leaf}`, not in `{}`",
                    module.qualifier, module.path
                ),
                span,
                format!(
                    "add the leaf `{leaf}` from `leafs/` of the RustScript repository to `[dependencies]` in `rsc.toml`, write `use {leaf}` and call `{leaf}::{name}(...)`"
                ),
            );
            return reported(args, span);
        }

        let functions = module.function_names();
        let help = if functions.is_empty() {
            let methods: Vec<String> = module
                .capabilities
                .iter()
                .flat_map(|(capability, methods)| {
                    methods
                        .iter()
                        .map(move |method| format!("`{capability}.{method}(...)`"))
                })
                .collect();
            format!(
                "`{}` has no functions; what it does is called on its capability: {}",
                module.path,
                methods.join(", ")
            )
        } else {
            let list = format!(
                "`{}` has the functions {}",
                module.path,
                list_of(&functions)
            );
            match closest(name, &functions) {
                Some(close) => format!("did you mean `{}::{close}`? {list}", module.qualifier),
                None => list,
            }
        };
        self.report(
            format!("module `{}` has no function `{name}`", module.path),
            span,
            help,
        );
        reported(args, span)
    }
}

/// The official leaf a function of a standard module moved to.
fn moved_function(module: &str, name: &str) -> Option<&'static str> {
    const CRYPTO_PKI: &[&str] = &[
        "shake",
        "checksum",
        "pbkdf2",
        "open",
        "parse_private_key",
        "parse_public_key",
        "public_key",
        "verify",
        "decrypt",
        "shared_secret",
        "parse_certificate",
        "issued_by",
        "system_roots",
        "verify_chain",
        "create_certificate",
        "create_csr",
        "parse_csr",
        "create_crl",
        "parse_crl",
        "crl_issued_by",
    ];
    match module {
        "std/crypto" if CRYPTO_PKI.contains(&name) => Some("crypto_pki"),
        _ => None,
    }
}

/// A function a standard module no longer has, the one that took its
/// place, and how a call is written with it.
fn replaced_function(module: &str, name: &str) -> Option<(&'static str, &'static str)> {
    match (module, name) {
        ("std/crypto", "sha256") => Some((
            "hash",
            "write `crypto::hash(Bytes.from_utf8(text)).to_hex()`: hashes take and give `Bytes`, and `Hash::Sha256` is the default algorithm",
        )),
        ("std/crypto", "hmac_sha256") => Some((
            "hmac",
            "write `crypto::hmac(Bytes.from_utf8(key), Bytes.from_utf8(message)).to_hex()`: HMAC takes and gives `Bytes`, and `Hash::Sha256` is the default algorithm",
        )),
        _ => None,
    }
}

/// What stands where a call was reported: its arguments are still checked,
/// and nothing else is said about the call.
/// The internal name of a constant of a standard module, which source
/// cannot write: `math::PI` is read as it.
fn std_const_name(qualifier: &str, name: &str) -> String {
    format!("std/{qualifier}{MODULE_SEPARATOR}{name}")
}

fn reported(args: Vec<CallArg>, span: Span) -> Expr {
    Expr::Call {
        callee: Box::new(Expr::Ident(REPORTED_EXPR.to_string(), span)),
        type_args: Vec::new(),
        args,
        span,
    }
}

/// `crypto::hash` where a value is expected, as in `.map(crypto::hash)`:
/// the function that passes its arguments on.
fn function_value(module: &StdModule, sig: &FnSig, span: Span) -> Expr {
    let required: Vec<_> = sig
        .params
        .iter()
        .filter(|param| param.default.is_none())
        .collect();
    let call = Expr::MethodCall {
        receiver: Box::new(Expr::Ident(std_functions_name(module.qualifier), span)),
        method: sig.name.clone(),
        optional: false,
        type_args: Vec::new(),
        args: required
            .iter()
            .map(|param| CallArg {
                label: None,
                value: Expr::Ident(param.name.clone(), span),
                span,
            })
            .collect(),
        span,
    };
    Expr::Closure {
        params: required
            .iter()
            .map(|param| ClosureParam {
                name: param.name.clone(),
                ty: sig.type_params.is_empty().then(|| param.ty.clone()),
                span,
            })
            .collect(),
        return_type: None,
        capabilities: Vec::new(),
        body: Block {
            stmts: Vec::new(),
            tail: Some(Box::new(call)),
            span,
        },
        span,
    }
}

fn list_of(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

fn closest<'a>(wanted: &str, names: &[&'a str]) -> Option<&'a str> {
    names
        .iter()
        .map(|name| (edit_distance(wanted, name), *name))
        .filter(|(distance, name)| *distance <= 2 && *distance < name.len())
        .min()
        .map(|(_, name)| name)
}

fn edit_distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, left_char) in left.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, right_char) in right.iter().enumerate() {
            let substitution = diagonal + usize::from(left_char != *right_char);
            diagonal = row[j + 1];
            row[j + 1] = substitution.min(row[j] + 1).min(row[j + 1] + 1);
        }
    }
    row[right.len()]
}

/// `<Degree>(raw, 201)` as the author wrote it, or `(...)` when an argument
/// is more than a name, a field or a literal.
fn call_text(type_args: &[TypeExpr], args: &[CallArg]) -> String {
    let types: Option<Vec<String>> = type_args.iter().map(type_text).collect();
    let types = match types {
        Some(types) if !types.is_empty() => format!("<{}>", types.join(", ")),
        _ => String::new(),
    };
    let texts: Option<Vec<String>> = args
        .iter()
        .map(|arg| {
            let value = expr_text(&arg.value)?;
            Some(match &arg.label {
                Some(label) => format!("{label} = {value}"),
                None => value,
            })
        })
        .collect();
    match texts {
        Some(texts) => format!("{types}({})", texts.join(", ")),
        None => format!("{types}(...)"),
    }
}

fn type_text(ty: &TypeExpr) -> Option<String> {
    match ty {
        TypeExpr::Unit(_) => Some("()".to_string()),
        TypeExpr::Named { name, args, .. } if args.is_empty() => Some(name.clone()),
        TypeExpr::Named { name, args, .. } => {
            let args: Option<Vec<String>> = args.iter().map(type_text).collect();
            Some(format!("{name}<{}>", args?.join(", ")))
        }
        TypeExpr::Optional(inner, _) => Some(format!("{}?", type_text(inner)?)),
        TypeExpr::Tuple(_, _) | TypeExpr::Fn { .. } => None,
    }
}

fn expr_text(expr: &Expr) -> Option<String> {
    match expr {
        Expr::Ident(name, _) => Some(name.clone()),
        Expr::SelfVal(_) => Some("self".to_string()),
        Expr::Int(value, _) => Some(value.to_string()),
        Expr::Bool(value, _) => Some(value.to_string()),
        Expr::String(value, _) if !value.contains(['"', '\\', '\n', '$']) => {
            Some(format!("\"{value}\""))
        }
        Expr::Path(segments, _) => Some(segments.join("::")),
        Expr::Field {
            base,
            field,
            optional: false,
            ..
        } => Some(format!("{}.{field}", expr_text(base)?)),
        Expr::MethodCall {
            receiver,
            method,
            optional: false,
            type_args,
            args,
            ..
        } if type_args.is_empty() && args.is_empty() => {
            Some(format!("{}.{method}()", expr_text(receiver)?))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_function_name_belongs_once_to_a_standard_module() {
        for module in std_modules() {
            let mut names = module.function_names();
            let count = names.len();
            names.dedup();
            assert_eq!(names.len(), count, "{}", module.path);
        }
    }

    #[test]
    fn functions_are_the_declarations_without_an_effect() {
        let moved: Vec<(&str, Vec<&str>)> = std_modules()
            .iter()
            .filter(|module| !module.functions.is_empty())
            .map(|module| (module.path, module.function_names()))
            .collect();
        assert_eq!(
            moved,
            vec![
                (
                    "std/http",
                    vec![
                        "bad_request",
                        "build_multipart",
                        "bytes",
                        "content_type_of",
                        "cookie_header",
                        "dump_client_request",
                        "dump_request",
                        "dump_response",
                        "extension_of",
                        "forward",
                        "html",
                        "json",
                        "not_found",
                        "parse_multipart",
                        "parse_query",
                        "redirect",
                        "sse",
                        "sse_stream",
                        "store_cookies",
                        "text",
                    ]
                ),
                ("std/json", vec!["decode", "encode", "parse"]),
                (
                    "std/crypto",
                    vec![
                        "constant_time_equal",
                        "hash",
                        "hkdf",
                        "hmac",
                        "verify_password"
                    ]
                ),
                ("std/env", vec!["parse_args"]),
                (
                    "std/url",
                    vec![
                        "build",
                        "build_query",
                        "escape",
                        "escape_path",
                        "parse",
                        "parse_query",
                        "unescape",
                        "unescape_path",
                    ]
                ),
                (
                    "std/encoding",
                    vec![
                        "build_csv",
                        "build_der",
                        "build_pem",
                        "build_table",
                        "parse_csv",
                        "parse_der",
                        "parse_pem"
                    ]
                ),
                ("std/math", vec!["float_from_bits"]),
                (
                    "std/path",
                    vec![
                        "base", "clean", "dir", "ext", "is_abs", "join", "matches", "relative"
                    ]
                ),
                (
                    "std/regex",
                    vec![
                        "escape", "find", "find_all", "is_match", "parse", "replace", "split"
                    ]
                ),
                ("std/html", vec!["escape", "unescape"]),
                ("std/xml", vec!["build", "decode", "encode", "parse"]),
                ("std/net", vec!["contains", "parse_ip", "parse_prefix"]),
                (
                    "std/mail",
                    vec![
                        "format_address",
                        "parse_address",
                        "parse_address_list",
                        "parse_message"
                    ]
                ),
                (
                    "std/image",
                    vec![
                        "crop",
                        "decode",
                        "draw",
                        "encode",
                        "format_of",
                        "new",
                        "pixel",
                        "resize",
                        "set_pixel"
                    ]
                ),
                ("std/template", vec!["parse", "render_html", "render_text"]),
                ("std/errors", vec!["has_kind", "root"]),
            ]
        );
    }

    #[test]
    fn extensions_are_the_methods_of_the_modules_without_functions() {
        let added: Vec<(&str, &str, usize)> = std_modules()
            .iter()
            .filter(|module| module.functions.is_empty() && !module.extensions.is_empty())
            .map(|module| {
                (
                    module.path,
                    module.extensions[0].0.as_str(),
                    module.extensions.len(),
                )
            })
            .collect();
        assert_eq!(
            added,
            vec![
                ("std/list", "List", 24),
                ("std/map", "Map", 5),
                ("std/text", "String", 35)
            ]
        );
    }
}

//! Fast AST-based symbol indexer (`rsc symbols --json <target>`) powering
//! VS Code Hover, Go-to-Definition, and Autocomplete even when files have type errors.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use rsc_diagnostics::{SourceMap, Span};
use rsc_leafs::preamble_for_imports;
use rsc_parser::ast::{FnDecl, FnSig, Item, Module, Receiver, TypeExpr, VariantKind};
use rsc_parser::parse_source;
use rsc_pkg::{Manifest, PackageKind, find_project_root};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct SymbolField {
    pub name: String,
    pub ty: String,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SymbolMethod {
    pub name: String,
    pub signature: String,
    pub file: Option<String>,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct SymbolEntry {
    pub name: String,
    /// The module the symbol belongs to, as a `use` line of the project
    /// writes it: `billing/tax`, `labels/render` for a module of the package
    /// `labels`, and empty for the root module, a single file and the
    /// standard library. Two modules may each have a symbol of one name.
    pub module: String,
    pub kind: &'static str,
    pub detail: String,
    pub signature: String,
    pub file: Option<String>,
    pub line: usize,
    pub col: usize,
    pub fields: Vec<SymbolField>,
    pub methods: Vec<SymbolMethod>,
}

#[derive(Serialize)]
struct SymbolsOutput {
    ok: bool,
    symbols: Vec<SymbolEntry>,
}

fn format_type_expr(te: &TypeExpr) -> String {
    match te {
        TypeExpr::Unit(_) => "()".to_string(),
        TypeExpr::Named { name, args, .. } => {
            if args.is_empty() {
                name.clone()
            } else {
                let inner: Vec<_> = args.iter().map(format_type_expr).collect();
                format!("{name}<{}>", inner.join(", "))
            }
        }
        TypeExpr::Optional(inner, _) => format!("{}?", format_type_expr(inner)),
        TypeExpr::Tuple(elems, _) => {
            let inner: Vec<_> = elems.iter().map(format_type_expr).collect();
            format!("({})", inner.join(", "))
        }
        TypeExpr::Fn {
            params,
            ret,
            capabilities,
            ..
        } => {
            let ps: Vec<_> = params.iter().map(format_type_expr).collect();
            let caps = if capabilities.is_empty() {
                String::new()
            } else {
                format!(" !{}", capabilities.join(", !"))
            };
            format!("fn({}) -> {}{caps}", ps.join(", "), format_type_expr(ret))
        }
    }
}

fn format_fn_sig(sig: &FnSig, include_pub: bool) -> String {
    let vis = if include_pub && sig.is_pub {
        "pub "
    } else {
        ""
    };
    let tps = if sig.type_params.is_empty() {
        String::new()
    } else {
        format!("<{}>", sig.type_params.join(", "))
    };
    let mut parts = Vec::new();
    match sig.receiver {
        Receiver::None => {}
        Receiver::SelfVal => parts.push("self".to_string()),
        Receiver::MutSelf => parts.push("mut self".to_string()),
    }
    for p in &sig.params {
        parts.push(format!("{}: {}", p.name, format_type_expr(&p.ty)));
    }
    let ret = match &sig.return_type {
        Some(rt) => format!(" -> {}", format_type_expr(rt)),
        None => String::new(),
    };
    let caps = if sig.capabilities.is_empty() {
        String::new()
    } else {
        format!(" !{}", sig.capabilities.join(", !"))
    };
    format!("{vis}fn {}{tps}({}){ret}{caps}", sig.name, parts.join(", "))
}

fn loc_for(sm: &SourceMap, span: Span) -> (Option<String>, usize, usize) {
    let Some(sf) = sm.get(span.file_id) else {
        return (None, 1, 1);
    };
    let (line, col) = sf.line_col(span.start);
    if sf.name == "<std>" {
        (None, line, col)
    } else {
        let abs = fs::canonicalize(&sf.name)
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_else(|_| sf.name.clone());
        (Some(abs), line, col)
    }
}

fn collect_rsx_in(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut sorted: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    sorted.sort_by_key(|e| e.path());
    for entry in sorted {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || matches!(name, "target" | "node_modules" | "prebuilt") {
            continue;
        }
        if p.is_dir() {
            collect_rsx_in(&p, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some("rsx") {
            out.push(p);
        }
    }
}

/// The module of `file` inside a package: the folders between the source
/// folder of the package (`src/` when it has one) and the file.
fn module_in_package(package_dir: &Path, file: &Path) -> String {
    let src_dir = package_dir.join("src");
    let source_dir = if src_dir.is_dir() {
        src_dir
    } else {
        package_dir.to_path_buf()
    };
    file.parent()
        .and_then(|folder| folder.strip_prefix(&source_dir).ok())
        .map(|folders| folders.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

/// The module of `file` inside a native leaf, whose modules are its contract
/// files: empty for the root contract, `labels` for `contract/labels.rsx`.
/// `None` for a file that is no contract of the leaf.
fn module_in_leaf(leaf_dir: &Path, root_contract: &str, file: &Path) -> Option<String> {
    let root = leaf_dir.join(root_contract);
    if file == root {
        return Some(String::new());
    }
    let module = file.with_extension("");
    let relative = module.strip_prefix(root.with_extension("")).ok()?;
    Some(relative.to_string_lossy().replace('\\', "/"))
}

/// Every `.rsx` file of the project and of its dependencies with the module
/// it belongs to.
fn gather_project_files(proj_root: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    if let Ok(manifest) = Manifest::from_dir(proj_root) {
        for (dep_name, spec) in &manifest.dependencies {
            let det = spec.as_detailed();
            let dep_dir = if let Some(rel) = &det.path {
                let p = Path::new(rel);
                if p.is_relative() {
                    proj_root.join(p)
                } else {
                    p.to_path_buf()
                }
            } else {
                let base = proj_root.join(".rsc").join("deps").join(dep_name);
                if let Some(sub) = &det.subpath {
                    base.join(sub)
                } else {
                    base
                }
            };
            let mut dep_files = Vec::new();
            collect_rsx_in(&dep_dir, &mut dep_files);
            let leaf_contract = Manifest::from_dir(&dep_dir)
                .ok()
                .filter(|manifest| manifest.package.kind == PackageKind::Leaf)
                .map(|manifest| manifest.leaf_config().contract);
            for file in dep_files {
                let in_package = match &leaf_contract {
                    Some(contract) => match module_in_leaf(&dep_dir, contract, &file) {
                        Some(module) => module,
                        None => continue,
                    },
                    None => module_in_package(&dep_dir, &file),
                };
                let module = match in_package.as_str() {
                    "" => dep_name.clone(),
                    folders => format!("{dep_name}/{folders}"),
                };
                files.push((file, module));
            }
        }
    }
    let mut own_files = Vec::new();
    collect_rsx_in(proj_root, &mut own_files);
    for file in own_files {
        let module = module_in_package(proj_root, &file);
        files.push((file, module));
    }
    files
}

/// `std/http` for `json`: the standard module that declares the function.
fn std_module_of_function(name: &str) -> String {
    rsc_leafs::std_modules::std_modules()
        .iter()
        .find(|module| module.functions.iter().any(|sig| sig.name == name))
        .map(|module| module.path.to_string())
        .unwrap_or_default()
}

pub fn extract_symbols_json(target: &Path) -> String {
    let files = if let Some(proj_root) = find_project_root(target) {
        gather_project_files(&proj_root)
    } else if target.is_file() {
        vec![(target.to_path_buf(), String::new())]
    } else {
        let mut out = Vec::new();
        collect_rsx_in(target, &mut out);
        out.into_iter().map(|file| (file, String::new())).collect()
    };

    let mut sm = SourceMap::new();
    let mut user_items = Vec::new();
    let mut module_of_file: HashMap<u32, String> = HashMap::new();
    for (f, module) in &files {
        if let Ok(src) = fs::read_to_string(f) {
            let fid = sm.add_file(f.to_string_lossy().to_string(), &src);
            module_of_file.insert(fid, module.clone());
            let (m, _) = parse_source(fid, &src);
            user_items.extend(m.items);
        }
    }
    let module_of = |span: Span| {
        module_of_file
            .get(&span.file_id)
            .cloned()
            .unwrap_or_default()
    };

    let probe = Module {
        items: user_items.clone(),
        span: Span::new(0, 0, 0),
    };
    let preamble = preamble_for_imports(&probe);
    let mut all_items = Vec::new();
    let mut std_file = None;
    if !preamble.is_empty() {
        let std_fid = sm.add_file("<std>", &preamble);
        std_file = Some(std_fid);
        let (std_m, _) = parse_source(std_fid, &preamble);
        all_items.extend(std_m.items);
    }
    all_items.extend(user_items);

    // Keyed by name and module: two modules may each have a symbol of one name.
    let mut symbols_by_name: BTreeMap<(String, String), SymbolEntry> = BTreeMap::new();
    let mut impl_methods: BTreeMap<(String, String), Vec<SymbolMethod>> = BTreeMap::new();

    for item in &all_items {
        match item {
            Item::Struct(s) => {
                let (file, line, col) = loc_for(&sm, s.span);
                let vis = if s.is_pub { "pub " } else { "" };
                let tps = if s.type_params.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", s.type_params.join(", "))
                };
                let detail = format!("{vis}struct {}{tps}", s.name);
                let mut sig = format!("{detail} {{\n");
                let mut fields = Vec::new();
                for fd in &s.fields {
                    let fvis = if fd.is_pub { "pub " } else { "" };
                    let fty = format_type_expr(&fd.ty);
                    sig.push_str(&format!("    {fvis}{}: {fty},\n", fd.name));
                    let (_, fl, fc) = loc_for(&sm, fd.span);
                    fields.push(SymbolField {
                        name: fd.name.clone(),
                        ty: fty,
                        line: fl,
                        col: fc,
                    });
                }
                sig.push('}');
                symbols_by_name.insert(
                    (s.name.clone(), module_of(s.span)),
                    SymbolEntry {
                        name: s.name.clone(),
                        module: module_of(s.span),
                        kind: "struct",
                        detail,
                        signature: sig,
                        file,
                        line,
                        col,
                        fields,
                        methods: Vec::new(),
                    },
                );
            }
            Item::Enum(e) => {
                let (file, line, col) = loc_for(&sm, e.span);
                let vis = if e.is_pub { "pub " } else { "" };
                let tps = if e.type_params.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", e.type_params.join(", "))
                };
                let detail = format!("{vis}enum {}{tps}", e.name);
                let mut sig = format!("{detail} {{\n");
                for v in &e.variants {
                    match &v.kind {
                        VariantKind::Unit => sig.push_str(&format!("    {},\n", v.name)),
                        VariantKind::Tuple(ts) => {
                            let inner: Vec<_> = ts.iter().map(format_type_expr).collect();
                            sig.push_str(&format!("    {}({}),\n", v.name, inner.join(", ")));
                        }
                        VariantKind::Struct(fs_decl) => {
                            let inner: Vec<_> = fs_decl
                                .iter()
                                .map(|fd| format!("{}: {}", fd.name, format_type_expr(&fd.ty)))
                                .collect();
                            sig.push_str(&format!("    {} {{ {} }},\n", v.name, inner.join(", ")));
                        }
                    }
                }
                sig.push('}');
                symbols_by_name.insert(
                    (e.name.clone(), module_of(e.span)),
                    SymbolEntry {
                        name: e.name.clone(),
                        module: module_of(e.span),
                        kind: "enum",
                        detail,
                        signature: sig,
                        file,
                        line,
                        col,
                        fields: Vec::new(),
                        methods: Vec::new(),
                    },
                );
            }
            Item::Interface(iface) => {
                let (file, line, col) = loc_for(&sm, iface.span);
                let vis = if iface.is_pub { "pub " } else { "" };
                let tps = if iface.type_params.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", iface.type_params.join(", "))
                };
                let detail = format!("{vis}interface {}{tps}", iface.name);
                let mut sig = format!("{detail} {{\n");
                let mut methods = Vec::new();
                for m in &iface.methods {
                    let msig = format_fn_sig(m, false);
                    sig.push_str(&format!("    {msig}\n"));
                    let (mf, ml, mc) = loc_for(&sm, m.span);
                    methods.push(SymbolMethod {
                        name: m.name.clone(),
                        signature: msig,
                        file: mf,
                        line: ml,
                        col: mc,
                    });
                }
                sig.push('}');
                symbols_by_name.insert(
                    (iface.name.clone(), module_of(iface.span)),
                    SymbolEntry {
                        name: iface.name.clone(),
                        module: module_of(iface.span),
                        kind: "interface",
                        detail,
                        signature: sig,
                        file,
                        line,
                        col,
                        fields: Vec::new(),
                        methods,
                    },
                );
            }
            Item::Capability(cap) => {
                let (file, line, col) = loc_for(&sm, cap.span);
                let vis = if cap.is_pub { "pub " } else { "" };
                let detail = format!("{vis}capability {}", cap.name);
                let mut sig = format!("{detail} {{\n");
                let mut methods = Vec::new();
                for m in &cap.methods {
                    let msig = format_fn_sig(m, false);
                    sig.push_str(&format!("    {msig}\n"));
                    let (mf, ml, mc) = loc_for(&sm, m.span);
                    methods.push(SymbolMethod {
                        name: m.name.clone(),
                        signature: msig,
                        file: mf,
                        line: ml,
                        col: mc,
                    });
                }
                sig.push('}');
                symbols_by_name.insert(
                    (cap.name.clone(), module_of(cap.span)),
                    SymbolEntry {
                        name: cap.name.clone(),
                        module: module_of(cap.span),
                        kind: "capability",
                        detail,
                        signature: sig,
                        file,
                        line,
                        col,
                        fields: Vec::new(),
                        methods,
                    },
                );
            }
            Item::Fn(FnDecl { sig: declared, .. }) | Item::FnSig(declared) => {
                let (file, line, col) = loc_for(&sm, declared.span);
                let sig = format_fn_sig(declared, true);
                // A function of a standard module is called through it.
                let module = match item {
                    Item::FnSig(_) if Some(declared.span.file_id) == std_file => {
                        std_module_of_function(&declared.name)
                    }
                    _ => module_of(declared.span),
                };
                symbols_by_name.insert(
                    (declared.name.clone(), module.clone()),
                    SymbolEntry {
                        name: declared.name.clone(),
                        module,
                        kind: "fn",
                        detail: sig.clone(),
                        signature: sig,
                        file,
                        line,
                        col,
                        fields: Vec::new(),
                        methods: Vec::new(),
                    },
                );
            }
            Item::Impl(imp) => {
                let list = impl_methods
                    .entry((imp.target.clone(), module_of(imp.span)))
                    .or_default();
                for m in &imp.methods {
                    let (mf, ml, mc) = loc_for(&sm, m.sig.span);
                    list.push(SymbolMethod {
                        name: m.sig.name.clone(),
                        signature: format_fn_sig(&m.sig, true),
                        file: mf,
                        line: ml,
                        col: mc,
                    });
                }
            }
            Item::Const(decl) => {
                let (file, line, col) = loc_for(&sm, decl.span);
                let vis = if decl.is_pub { "pub " } else { "" };
                let detail = format!("{vis}const {}: {}", decl.name, format_type_expr(&decl.ty));
                symbols_by_name.insert(
                    (decl.name.clone(), module_of(decl.span)),
                    SymbolEntry {
                        name: decl.name.clone(),
                        module: module_of(decl.span),
                        kind: "const",
                        signature: detail.clone(),
                        detail,
                        file,
                        line,
                        col,
                        fields: Vec::new(),
                        methods: Vec::new(),
                    },
                );
            }
            Item::Use(_) | Item::Test(_) => {}
        }
    }

    for (target, methods) in impl_methods {
        if let Some(sym) = symbols_by_name.get_mut(&target) {
            sym.methods.extend(methods);
        }
    }

    let out = SymbolsOutput {
        ok: true,
        symbols: symbols_by_name.into_values().collect(),
    };
    serde_json::to_string(&out).unwrap_or_else(|_| "{\"ok\":false,\"symbols\":[]}".to_string())
}

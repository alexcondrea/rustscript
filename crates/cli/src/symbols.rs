//! Fast AST-based symbol indexer (`rsc symbols --json <target>`) powering
//! VS Code Hover, Go-to-Definition, and Autocomplete even when files have type errors.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use rsc_diagnostics::{SourceMap, Span};
use rsc_leafs::preamble_for_imports;
use rsc_parser::ast::{FnSig, Item, Module, Receiver, TypeExpr, VariantKind};
use rsc_parser::parse_source;
use rsc_pkg::{Manifest, find_project_root};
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
                format!(" !{}", capabilities.join(", "))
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
        format!(" !{}", sig.capabilities.join(", "))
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

fn gather_project_files(proj_root: &Path) -> Vec<PathBuf> {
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
            collect_rsx_in(&dep_dir, &mut files);
        }
    }
    collect_rsx_in(proj_root, &mut files);
    files
}

pub fn extract_symbols_json(target: &Path) -> String {
    let files = if let Some(proj_root) = find_project_root(target) {
        gather_project_files(&proj_root)
    } else if target.is_file() {
        vec![target.to_path_buf()]
    } else {
        let mut out = Vec::new();
        collect_rsx_in(target, &mut out);
        out
    };

    let mut sm = SourceMap::new();
    let mut user_items = Vec::new();
    for f in &files {
        if let Ok(src) = fs::read_to_string(f) {
            let fid = sm.add_file(f.to_string_lossy().to_string(), &src);
            let (m, _) = parse_source(fid, &src);
            user_items.extend(m.items);
        }
    }

    let probe = Module {
        items: user_items.clone(),
        span: Span::new(0, 0, 0),
    };
    let preamble = preamble_for_imports(&probe);
    let mut all_items = Vec::new();
    if !preamble.is_empty() {
        let std_fid = sm.add_file("<std>", &preamble);
        let (std_m, _) = parse_source(std_fid, &preamble);
        all_items.extend(std_m.items);
    }
    all_items.extend(user_items);

    let mut symbols_by_name: BTreeMap<String, SymbolEntry> = BTreeMap::new();
    let mut impl_methods: BTreeMap<String, Vec<SymbolMethod>> = BTreeMap::new();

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
                    s.name.clone(),
                    SymbolEntry {
                        name: s.name.clone(),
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
                    e.name.clone(),
                    SymbolEntry {
                        name: e.name.clone(),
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
                    iface.name.clone(),
                    SymbolEntry {
                        name: iface.name.clone(),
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
                    cap.name.clone(),
                    SymbolEntry {
                        name: cap.name.clone(),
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
            Item::Fn(f) => {
                let (file, line, col) = loc_for(&sm, f.sig.span);
                let sig = format_fn_sig(&f.sig, true);
                symbols_by_name.insert(
                    f.sig.name.clone(),
                    SymbolEntry {
                        name: f.sig.name.clone(),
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
                let list = impl_methods.entry(imp.target.clone()).or_default();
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
            Item::Use(_) | Item::Test(_) => {}
        }
    }

    for (target_name, methods) in impl_methods {
        if let Some(sym) = symbols_by_name.get_mut(&target_name) {
            sym.methods.extend(methods);
        }
    }

    let out = SymbolsOutput {
        ok: true,
        symbols: symbols_by_name.into_values().collect(),
    };
    serde_json::to_string(&out).unwrap_or_else(|_| "{\"ok\":false,\"symbols\":[]}".to_string())
}

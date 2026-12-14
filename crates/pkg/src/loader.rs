//! Dependency resolver, pure-package security verifier, native Leaf builder,
//! and `dlopen` (`libloading`) capability plugin loader.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use libloading::Library;
use rsc_diagnostics::{Diagnostic, MODULE_SEPARATOR, SourceMap, Span};
use rsc_ir::{Ty, lower_module};
use rsc_leaf_sdk::{LEAF_INTERFACE, LEAF_WIRE, LeafError, RscBuf, wire};
use rsc_leafs::json::{json_value_to_rsc, leaf_value_to_rsc};
use rsc_leafs::{
    ERROR_DECL, STD_MODULES_WITH_ERROR, SqlState, parse_std_preamble, preamble_for_imports,
};
use rsc_parser::ast::{
    Block, CallArg, CapabilityDecl, Expr, FnDecl, FnSig, Item, Module, TypeExpr,
};
use rsc_parser::parse_source;
use rsc_typeck::{TypeEnv, check_module_scoped};
use rsc_vm::{CompiledProgram, HostCapabilityHandler, Value, Vm, compile_program};

use crate::manifest::{
    LeafConfig, Manifest, PackageKind, clone_git_repo, parse_git_spec, resolve_subpath,
};
use crate::modules::{FileInput, PackageInput, resolve};

static CARGO_BUILD_LOCK: Mutex<()> = Mutex::new(());

type LeafInvokeFn = unsafe extern "C" fn(*const u8, usize, *const u8, usize) -> RscBuf;
type LeafFreeFn = unsafe extern "C" fn(RscBuf);
type LeafInterfaceFn = unsafe extern "C" fn() -> u32;

struct NativeLeafHandle {
    _lib: Library,
    invoke: LeafInvokeFn,
    /// `rsc_leaf_invoke_wire`, for a library that speaks the wire format.
    invoke_wire: Option<LeafInvokeFn>,
    free: LeafFreeFn,
}

/// How the values of a call cross into a leaf library and back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeafTransport {
    /// UTF-8 JSON through `rsc_leaf_invoke`: a library built before the
    /// wire format.
    Json,
    /// The binary wire format of `rsc-leaf-sdk` through
    /// `rsc_leaf_invoke_wire`.
    Wire,
}

// SAFETY: `libloading::Library` is `Send + Sync` on supported platforms, and
// `LeafInvokeFn` / `LeafFreeFn` are plain `extern "C"` function pointers.
unsafe impl Send for NativeLeafHandle {}
unsafe impl Sync for NativeLeafHandle {}

/// A loaded native leaf: a package whose code is a dynamically loaded shared
/// library.
#[derive(Clone)]
pub struct LoadedLeaf {
    pub package_name: String,
    /// The directory of the package, with its `rsc.toml` and contracts.
    pub dir: PathBuf,
    /// The capabilities that its contracts declare, as written.
    pub capabilities: Vec<String>,
    /// The contract files, each with its path below `dir`.
    pub contracts: Vec<(PathBuf, String)>,
    pub library_path: PathBuf,
    /// Which interface of `rsc-leaf-sdk` the library speaks.
    pub interface: u32,
    /// How values cross into the library.
    pub transport: LeafTransport,
    /// What a VM calls into the library: one handler per capability, and one
    /// per module with plain functions, under the internal name of the
    /// native side of that module.
    handlers: Vec<(String, HostCapabilityHandler)>,
    pub load_time_ms: f64,
}

impl LoadedLeaf {
    /// Makes the library answer the calls of `vm`.
    pub fn attach(&self, vm: &mut Vm) {
        for (name, handler) in &self.handlers {
            vm.register_capability(name.clone(), handler.clone());
        }
    }
}

impl std::fmt::Debug for LoadedLeaf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedLeaf")
            .field("package_name", &self.package_name)
            .field("capabilities", &self.capabilities)
            .field("library_path", &self.library_path)
            .field("interface", &self.interface)
            .field("transport", &self.transport)
            .finish()
    }
}

/// A package of a loaded project as it lies on disk: the project itself or
/// one of the `.rsx` packages it depends on, directly or through another.
/// The folders of `files` below `source_dir` are the modules of the package.
#[derive(Debug, Clone)]
pub struct PackageLayout {
    pub dir: PathBuf,
    pub manifest: Manifest,
    pub source_dir: PathBuf,
    pub files: Vec<PathBuf>,
    /// The name of every dependency in the package's `rsc.toml` with the
    /// directory it resolved to.
    pub dependencies: Vec<(String, PathBuf)>,
}

/// Fully checked, compiled, and dynamically linked RustScript v0.2 project.
pub struct LoadedProject {
    pub root_dir: PathBuf,
    pub manifest: Manifest,
    /// The project first, then its `.rsx` packages.
    pub packages: Vec<PackageLayout>,
    pub user_module: Module,
    pub full_module: Module,
    pub env: TypeEnv,
    pub program: Arc<CompiledProgram>,
    pub leafs: Vec<LoadedLeaf>,
    pub loaded_files: Vec<PathBuf>,
    /// The warnings of the check and the source map that shows them.
    pub warnings: Vec<Diagnostic>,
    pub source_map: SourceMap,
}

impl LoadedProject {
    /// Registers all dynamically loaded external Capability Leafs onto `vm`.
    pub fn attach_leafs(&self, vm: &mut Vm) {
        for leaf in &self.leafs {
            leaf.attach(vm);
        }
    }

    /// Creates a ready-to-run [`Vm`] with all standard Leafs and external dynamic Leafs attached.
    pub fn new_vm(&self, sql_state: SqlState) -> Vm {
        let mut vm = Vm::from_arc(self.program.clone());
        rsc_leafs::attach_std_leafs(&mut vm, sql_state);
        self.attach_leafs(&mut vm);
        vm
    }
}

#[derive(Debug, Clone)]
struct ResolvedPackage {
    dir: PathBuf,
    manifest: Manifest,
}

#[derive(Default)]
struct ResolvedGraph {
    pure_packages: Vec<ResolvedPackage>,
    leaf_packages: Vec<ResolvedPackage>,
    visited: BTreeSet<PathBuf>,
    /// Where the dependency that a package calls `name` lives:
    /// `(package directory, name) -> dependency directory`.
    dependency_dirs: HashMap<(PathBuf, String), PathBuf>,
}

/// What a VM reaches in a leaf library under one capability name.
#[derive(Clone)]
enum NativeSide {
    /// The methods of a capability of the contract.
    Capability,
    /// The plain functions of a module: `module` is its path in the leaf
    /// (empty for the root contract), `qualifier` what a call is written
    /// with (`slug_leaf::`, `query::`).
    Functions { module: String, qualifier: String },
}

struct PendingHandler {
    /// The name the capability is registered under in the VM.
    vm_name: String,
    side: NativeSide,
    method_returns_result: HashMap<String, bool>,
}

struct PendingLeaf {
    pkg: ResolvedPackage,
    contracts: Vec<(PathBuf, String)>,
    handlers: Vec<PendingHandler>,
    fallback_returns_result: bool,
}

/// A contract file of a leaf with the module it is the contract of.
struct LeafContract {
    path: PathBuf,
    /// Its path below the directory of the leaf (`contract/query.rsx`).
    shown: String,
    module_path: Vec<String>,
}

/// The contracts of the leaf in `leaf_dir`: the root contract named in its
/// manifest when the file exists, and every `.rsx` file in the folder named
/// like that contract without its extension.
fn leaf_contracts(leaf_dir: &Path, leaf_cfg: &LeafConfig) -> Result<Vec<LeafContract>, String> {
    let shown = |path: &Path| {
        path.strip_prefix(leaf_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    };
    let root = leaf_dir.join(&leaf_cfg.contract);
    let mut contracts = Vec::new();
    if root.is_file() {
        contracts.push(LeafContract {
            shown: shown(&root),
            path: root.clone(),
            module_path: Vec::new(),
        });
    }
    let modules_dir = root.with_extension("");
    if modules_dir.is_dir() {
        let mut files = Vec::new();
        collect_rsx_recursive(&modules_dir, &mut files)?;
        files.sort();
        for file in files {
            let module_path = file
                .with_extension("")
                .strip_prefix(&modules_dir)
                .map(|relative| {
                    relative
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default();
            contracts.push(LeafContract {
                shown: shown(&file),
                path: file,
                module_path,
            });
        }
    }
    Ok(contracts)
}

/// The name under which the VM reaches the plain functions of a leaf module.
/// It cannot be written in source, and a message shows it as `qualifier`.
fn native_side_name(leaf_index: usize, module_path: &[String], qualifier: &str) -> String {
    format!(
        "leaf{leaf_index}/{}{MODULE_SEPARATOR}{qualifier}",
        module_path.join("/")
    )
}

/// The body of a function that a contract declares without one: the call
/// into the library, through the native side of its module.
fn native_function(sig: &FnSig, native_side: &str) -> FnDecl {
    let span = sig.span;
    let call = Expr::MethodCall {
        receiver: Box::new(Expr::Ident(native_side.to_string(), span)),
        method: sig.name.clone(),
        optional: false,
        type_args: Vec::new(),
        args: sig
            .params
            .iter()
            .map(|param| CallArg {
                label: None,
                value: Expr::Ident(param.name.clone(), span),
                span,
            })
            .collect(),
        span,
    };
    FnDecl {
        sig: sig.clone(),
        body: Block {
            stmts: Vec::new(),
            tail: Some(Box::new(call)),
            span,
        },
        span,
    }
}

/// Typechecked project metadata prior to compiling bytecode or `dlopen`ing `.so` Leafs.
pub struct CheckedProject {
    pub root_dir: PathBuf,
    pub manifest: Manifest,
    /// The project first, then its `.rsx` packages.
    pub packages: Vec<PackageLayout>,
    pub user_module: Module,
    pub full_module: Module,
    pub env: TypeEnv,
    pub loaded_files: Vec<PathBuf>,
    /// The warnings of the check, in the order of the files and lines, and the
    /// source map that shows them. The project checks and runs with them.
    pub warnings: Vec<Diagnostic>,
    pub source_map: SourceMap,
    pending_leafs: Vec<PendingLeaf>,
}

/// Walks upward from `target` (file or directory) to locate the nearest enclosing `rsc.toml`.
pub fn find_project_root(target: &Path) -> Option<PathBuf> {
    let start = if target.is_file() {
        target.parent()?
    } else {
        target
    };
    let canon = fs::canonicalize(start).unwrap_or_else(|_| start.to_path_buf());
    let mut cur: Option<&Path> = Some(canon.as_path());
    while let Some(dir) = cur {
        if dir.join("rsc.toml").is_file() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

/// Resolves dependencies, verifies pure-package security, and typechecks a project without
/// triggering native `cargo build` or `dlopen` — ideal for `<1ms` `rsc check --json` and `rsc fix`.
pub fn check_project_structured(
    project_dir: &Path,
) -> Result<CheckedProject, Result<(SourceMap, Vec<Diagnostic>), String>> {
    let root_dir = canonical_or_self(project_dir);
    let root_manifest = Manifest::from_dir(&root_dir).map_err(Err)?;

    let mut graph = ResolvedGraph::default();
    let mut stack = vec![root_dir.clone()];
    resolve_deps_recursive(&root_dir, &root_dir, &root_manifest, &mut stack, &mut graph)
        .map_err(Err)?;

    let mut sm = SourceMap::new();
    let mut all_diags: Vec<Diagnostic> = Vec::new();
    let mut import_diags: Vec<Diagnostic> = Vec::new();
    let mut loaded_files: Vec<PathBuf> = Vec::new();

    // 1. Read the contracts of every `"leaf"` dependency. A contract file is
    // a module of the leaf: its functions without a body get the call into
    // the library, and its capabilities are what the library answers.
    let package_index: HashMap<&Path, usize> = graph
        .pure_packages
        .iter()
        .chain(&graph.leaf_packages)
        .enumerate()
        .map(|(index, package)| (package.dir.as_path(), index + 1))
        .collect();
    let dependencies_of = |package_dir: &Path, manifest: &Manifest| {
        manifest
            .dependencies
            .keys()
            .filter_map(|name| {
                let dir = graph
                    .dependency_dirs
                    .get(&(package_dir.to_path_buf(), name.clone()))?;
                Some((name.clone(), *package_index.get(dir.as_path())?))
            })
            .collect::<HashMap<String, usize>>()
    };

    let mut leaf_inputs: Vec<PackageInput> = Vec::new();
    let mut shared_error: Option<Item> = None;
    let mut pending_leafs: Vec<PendingLeaf> = Vec::new();

    for (leaf_index, leaf_pkg) in graph.leaf_packages.iter().enumerate() {
        let leaf_cfg = leaf_pkg.manifest.leaf_config();
        let leaf_name = &leaf_pkg.manifest.package.name;
        let contracts = leaf_contracts(&leaf_pkg.dir, &leaf_cfg).map_err(Err)?;
        if contracts.is_empty() {
            return Err(Err(format!(
                "leaf package `{leaf_name}` contract `{}` not found",
                leaf_pkg.dir.join(&leaf_cfg.contract).display()
            )));
        }

        let mut input = PackageInput {
            name: leaf_name.clone(),
            is_root: false,
            is_leaf: true,
            dependencies: dependencies_of(&leaf_pkg.dir, &leaf_pkg.manifest),
            files: Vec::new(),
        };
        let mut handlers: Vec<PendingHandler> = Vec::new();
        let mut contract_files = Vec::new();

        for contract in contracts {
            loaded_files.push(contract.path.clone());
            contract_files.push((contract.path.clone(), contract.shown.clone()));
            let (file_id, contract_mod, c_diags) =
                parse_file_with_id(&mut sm, &contract.path).map_err(Err)?;
            all_diags.extend(c_diags);

            let qualifier = contract
                .module_path
                .last()
                .cloned()
                .unwrap_or_else(|| leaf_name.clone());
            let native_side = native_side_name(leaf_index, &contract.module_path, &qualifier);
            let mut native_methods: Vec<FnSig> = Vec::new();
            let mut error_is_pub = None;
            let mut items = Vec::with_capacity(contract_mod.items.len());

            for item in contract_mod.items {
                match item {
                    Item::Test(_) => {}
                    Item::Struct(ref decl) if decl.name == "Error" => {
                        error_is_pub = Some(decl.is_pub);
                        shared_error.get_or_insert(item);
                    }
                    Item::Enum(ref decl) if decl.name == "Error" => {
                        error_is_pub = Some(decl.is_pub);
                        shared_error.get_or_insert(item);
                    }
                    Item::Capability(ref cap) => {
                        handlers.push(PendingHandler {
                            vm_name: cap.name.clone(),
                            side: NativeSide::Capability,
                            method_returns_result: cap
                                .methods
                                .iter()
                                .map(|method| (method.name.clone(), fn_sig_returns_result(method)))
                                .collect(),
                        });
                        items.push(item);
                    }
                    Item::FnSig(sig) => {
                        if let Some(effect) = sig.capabilities.first() {
                            import_diags.push(
                                Diagnostic::error(
                                    "contract",
                                    format!(
                                        "function `{}` is declared outside a capability and cannot have the effect `!{effect}`",
                                        sig.name
                                    ),
                                    sig.span,
                                )
                                .with_help(format!(
                                    "an effect belongs to a capability: declare it as `capability {effect} {{ fn {}(...) }}`; a function outside a capability is pure",
                                    sig.name
                                )),
                            );
                        }
                        if !sig.type_params.is_empty() {
                            import_diags.push(
                                Diagnostic::error(
                                    "contract",
                                    format!(
                                        "function `{}` is declared outside a capability and cannot have a type parameter",
                                        sig.name
                                    ),
                                    sig.span,
                                )
                                .with_help(format!(
                                    "the library answers in JSON, and what it is read into has to be known at the call: declare it in a capability, where a call names the type (`Capability.{}<Row>(...)`), or give it a concrete return type",
                                    sig.name
                                )),
                            );
                        }
                        let mut declared = sig;
                        declared.capabilities.clear();
                        items.push(Item::Fn(native_function(&declared, &native_side)));
                        native_methods.push(FnSig {
                            is_pub: false,
                            requires: Vec::new(),
                            ..declared
                        });
                    }
                    other => items.push(other),
                }
            }

            if !native_methods.is_empty() {
                handlers.push(PendingHandler {
                    vm_name: native_side.clone(),
                    side: NativeSide::Functions {
                        module: contract.module_path.join("/"),
                        qualifier,
                    },
                    method_returns_result: native_methods
                        .iter()
                        .map(|method| (method.name.clone(), fn_sig_returns_result(method)))
                        .collect(),
                });
                items.push(Item::Capability(CapabilityDecl {
                    is_pub: false,
                    name: native_side,
                    methods: native_methods,
                    span: contract_mod.span,
                }));
            }

            input.files.push(FileInput {
                file_id,
                module_path: contract.module_path,
                folder: contract.shown,
                shared_error: error_is_pub,
                ast: Module {
                    items,
                    span: contract_mod.span,
                },
            });
        }

        if let Some(capability) = &leaf_cfg.capability
            && all_diags.is_empty()
            && !handlers
                .iter()
                .any(|handler| &handler.vm_name == capability)
        {
            return Err(Err(format!(
                "leaf package `{leaf_name}` names `capability = \"{capability}\"` under `[leaf]`, but no contract of it declares `capability {capability}`"
            )));
        }

        leaf_inputs.push(input);
        pending_leafs.push(PendingLeaf {
            pkg: leaf_pkg.clone(),
            contracts: contract_files,
            handlers,
            fallback_returns_result: leaf_cfg.returns_result.unwrap_or(false),
        });
    }

    // 2. Read the project and every `"pure"` dependency, each file with the
    // module its folder makes it part of. The project is package 0.
    let root_files = collect_root_rsx_files(&root_dir).map_err(Err)?;
    if root_files.is_empty() {
        return Err(Err(format!(
            "no `.rsx` files found in `{}`",
            root_dir.display()
        )));
    }
    let layout_of = |package_dir: &Path, manifest: &Manifest, files: &[PathBuf]| PackageLayout {
        dir: package_dir.to_path_buf(),
        manifest: manifest.clone(),
        source_dir: source_dir(package_dir),
        files: files.to_vec(),
        dependencies: manifest
            .dependencies
            .keys()
            .filter_map(|name| {
                let dir = graph
                    .dependency_dirs
                    .get(&(package_dir.to_path_buf(), name.clone()))?;
                Some((name.clone(), dir.clone()))
            })
            .collect(),
    };
    let mut layouts = vec![layout_of(&root_dir, &root_manifest, &root_files)];

    let mut packages = vec![PackageInput {
        name: root_manifest.package.name.clone(),
        is_root: true,
        is_leaf: false,
        dependencies: dependencies_of(&root_dir, &root_manifest),
        files: Vec::new(),
    }];
    for file_path in root_files {
        loaded_files.push(file_path.clone());
        let (file_id, ast, p_diags) = parse_file_with_id(&mut sm, &file_path).map_err(Err)?;
        all_diags.extend(p_diags);
        packages[0]
            .files
            .push(file_input(file_id, &root_dir, &file_path, ast));
    }

    for pure_pkg in &graph.pure_packages {
        let files = collect_package_rsx_files(&pure_pkg.dir).map_err(Err)?;
        if files.is_empty() {
            return Err(Err(format!(
                "pure package `{}` in `{}` contains no `.rsx` files",
                pure_pkg.manifest.package.name,
                pure_pkg.dir.display()
            )));
        }
        layouts.push(layout_of(&pure_pkg.dir, &pure_pkg.manifest, &files));
        let mut package = PackageInput {
            name: pure_pkg.manifest.package.name.clone(),
            is_root: false,
            is_leaf: false,
            dependencies: dependencies_of(&pure_pkg.dir, &pure_pkg.manifest),
            files: Vec::new(),
        };
        for file_path in files {
            loaded_files.push(file_path.clone());
            let (file_id, ast, p_diags) = parse_file_with_id(&mut sm, &file_path).map_err(Err)?;
            all_diags.extend(p_diags);
            if let Some(Item::Capability(cap)) = ast
                .items
                .iter()
                .find(|item| matches!(item, Item::Capability(_)))
            {
                return Err(Err(format!(
                    "security error: pure package `{}` (`{}`) cannot declare capability `{}` — only `kind = \"leaf\"` packages may declare `capability` blocks",
                    pure_pkg.manifest.package.name,
                    file_path.display(),
                    cap.name
                )));
            }
            package
                .files
                .push(file_input(file_id, &pure_pkg.dir, &file_path, ast));
        }
        packages.push(package);
    }
    packages.extend(leaf_inputs);

    let checked = check_packages(
        sm,
        all_diags,
        import_diags,
        packages,
        graph.pure_packages.len(),
        shared_error,
    )?;

    Ok(CheckedProject {
        root_dir,
        manifest: root_manifest,
        packages: layouts,
        user_module: checked.user_module,
        full_module: checked.full_module,
        env: checked.env,
        loaded_files,
        warnings: checked.warnings,
        source_map: checked.source_map,
        pending_leafs,
    })
}

struct CheckedPackages {
    user_module: Module,
    full_module: Module,
    env: TypeEnv,
    source_map: SourceMap,
    warnings: Vec<Diagnostic>,
}

type CheckFailed = Result<(SourceMap, Vec<Diagnostic>), String>;

/// The one check of a program, for a project and for loose files alike: the
/// module rules (`resolve`), the standard declarations the files import, and
/// the type checker. `packages` lists the root package first, then the pure
/// ones (`pure_count`), then the leafs; `all_diags` (what the parser
/// reported) and `import_diags` are what the caller found before.
fn check_packages(
    mut sm: SourceMap,
    mut all_diags: Vec<Diagnostic>,
    mut import_diags: Vec<Diagnostic>,
    packages: Vec<PackageInput>,
    pure_count: usize,
    shared_error: Option<Item>,
) -> Result<CheckedPackages, CheckFailed> {
    // An error about a spelling does not stop the later checks: it joins
    // what they report.
    if all_diags
        .iter()
        .any(|diagnostic| diagnostic.phase != rsc_diagnostics::SPELLING)
    {
        return Err(Ok((sm, all_diags)));
    }
    let spelling = std::mem::take(&mut all_diags);
    // Warnings are advice for the project that is checked, not for its
    // dependencies: only its own files get them, and only they get fixed.
    let own_files: std::collections::HashSet<u32> = packages
        .iter()
        .filter(|package| package.is_root)
        .flat_map(|package| package.files.iter().map(|file| file.file_id))
        .collect();

    import_diags.extend(own_error_clashes(&packages, shared_error.is_some()));

    // 3. Give the functions and types of every module their internal names.
    let mut resolution = resolve(packages).map_err(Err)?;
    import_diags.append(&mut resolution.diagnostics);
    let mut resolved = std::mem::take(&mut resolution.items).into_iter();
    let user_items: Vec<Item> = resolved.next().unwrap_or_default();
    let pure_items: Vec<Item> = resolved
        .by_ref()
        .take(pure_count)
        .flatten()
        .filter(|item| !matches!(item, Item::Test(_)))
        .collect();
    let mut leaf_items: Vec<Item> = resolved.flatten().collect();

    let user_declares_error =
        user_items.iter().any(is_error_type_item) || pure_items.iter().any(is_error_type_item);

    // The leafs share one `Error`, the first that a contract declares, unless
    // the project or a package declares its own. A `struct Error` is the
    // standard one, with its kind, whatever fields the contract wrote.
    if !user_declares_error && let Some(error) = shared_error {
        if matches!(error, Item::Struct(_)) {
            let error_fid = sm.add_file("<std>", ERROR_DECL);
            let (error_mod, _) = parse_source(error_fid, ERROR_DECL);
            leaf_items.splice(0..0, error_mod.items);
        } else {
            leaf_items.insert(0, error);
        }
    }

    let user_module = Module {
        items: user_items.clone(),
        span: Span::new(0, 0, 0),
    };

    // Inspect all `use` statements and existing `Error` declarations to build std preamble.
    let mut preamble_probe_items = Vec::new();
    preamble_probe_items.extend(pure_items.iter().cloned());
    preamble_probe_items.extend(leaf_items.iter().cloned());
    preamble_probe_items.extend(user_items.iter().cloned());
    let preamble_probe = Module {
        items: preamble_probe_items,
        span: Span::new(0, 0, 0),
    };
    let preamble_src = preamble_for_imports(&preamble_probe);

    let mut full_items = Vec::new();
    if !preamble_src.is_empty() {
        let std_fid = sm.add_file("<std>", &preamble_src);
        let (std_mod, std_diags) = parse_std_preamble(std_fid, &preamble_src);
        all_diags.extend(std_diags);
        full_items.extend(std_mod.items);
    }
    full_items.extend(pure_items);
    full_items.extend(leaf_items);
    full_items.extend(user_items);

    let full_module = Module {
        items: full_items,
        span: Span::new(0, 0, 0),
    };

    if !all_diags.is_empty() {
        return Err(Ok((sm, all_diags)));
    }

    let mut extension_scopes = std::mem::take(&mut resolution.extension_scopes);
    extension_scopes.standard_methods = rsc_leafs::std_extension_methods();
    let (env, tc_diags) = check_module_scoped(&full_module, extension_scopes);
    // `Json` is a type of `std/json`: where the file does not import it, the
    // module rules say so, and what the type checker adds is no news.
    let json_not_imported: HashSet<u32> = import_diags
        .iter()
        .filter(|diagnostic| diagnostic.message == "`Json` is not imported in this file")
        .map(|diagnostic| diagnostic.span.file_id)
        .collect();
    // A declaration of a contract that is an error is called by a function
    // the loader writes at its span: what the type checker finds there
    // follows from that error.
    let contract_errors: BTreeSet<Span> = import_diags
        .iter()
        .filter(|diagnostic| diagnostic.is_error() && diagnostic.phase == "contract")
        .map(|diagnostic| diagnostic.span)
        .collect();
    import_diags.extend(
        tc_diags
            .into_iter()
            .filter(|diagnostic| {
                !(json_not_imported.contains(&diagnostic.span.file_id)
                    && diagnostic.message.starts_with("unknown ")
                    && diagnostic.message.contains("`Json`"))
                    && !contract_errors.contains(&diagnostic.span)
            })
            .map(|diagnostic| resolution.explain(diagnostic)),
    );
    // The module rules and the type checker report into one list: show it in
    // the order of the files and lines.
    import_diags.sort_by_key(|diagnostic| (diagnostic.span.file_id, diagnostic.span.start));
    let all = rsc_diagnostics::with_spelling_errors(import_diags, spelling);
    if all.iter().any(Diagnostic::is_error) {
        return Err(Ok((sm, all)));
    }
    let all = all
        .into_iter()
        .filter(|warning| own_files.contains(&warning.span.file_id))
        .collect();

    Ok(CheckedPackages {
        user_module,
        full_module,
        env,
        source_map: sm,
        warnings: all,
    })
}

/// Loose `.rsx` files checked without an `rsc.toml`.
pub struct CheckedLoose {
    pub user_module: Module,
    pub full_module: Module,
    pub env: TypeEnv,
    pub loaded_files: Vec<PathBuf>,
    pub warnings: Vec<Diagnostic>,
    pub source_map: SourceMap,
}

/// Checks `.rsx` files that are not part of a project as the root package of
/// a project without dependencies and leafs: the files directly in `target`
/// are the root module, its folders are modules like `src/<folder>` of a
/// project. A file as `target` is the root module alone.
pub fn check_loose_structured(target: &Path) -> Result<CheckedLoose, CheckFailed> {
    if !target.exists() {
        return Err(Err(format!("path `{}` does not exist", target.display())));
    }
    let (base_dir, files) = if target.is_file() {
        let dir = target
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        (dir.to_path_buf(), vec![target.to_path_buf()])
    } else {
        let mut files = Vec::new();
        collect_rsx_recursive(target, &mut files).map_err(Err)?;
        files.sort();
        (target.to_path_buf(), files)
    };
    if files.is_empty() {
        return Err(Err(format!(
            "no `.rsx` files found in `{}`",
            target.display()
        )));
    }
    let name = fs::canonicalize(&base_dir)
        .ok()
        .and_then(|dir| {
            dir.file_name()
                .map(|name| name.to_string_lossy().to_string())
        })
        .unwrap_or_else(|| "main".to_string());

    let mut sm = SourceMap::new();
    let mut all_diags = Vec::new();
    let mut inputs = Vec::new();
    for file_path in &files {
        let (file_id, ast, p_diags) = parse_file_with_id(&mut sm, file_path).map_err(Err)?;
        all_diags.extend(p_diags);
        inputs.push(file_input_in(&base_dir, &base_dir, file_id, file_path, ast));
    }
    let checked = check_loose_package(sm, all_diags, name, inputs)?;
    Ok(CheckedLoose {
        user_module: checked.user_module,
        full_module: checked.full_module,
        env: checked.env,
        loaded_files: files,
        warnings: checked.warnings,
        source_map: checked.source_map,
    })
}

/// [`check_loose_structured`] for one source that is not on disk.
pub fn check_loose_source(source: &str) -> Result<CheckedLoose, CheckFailed> {
    let mut sm = SourceMap::new();
    let file_id = sm.add_file("<source>", source);
    let (ast, all_diags) = parse_source(file_id, source);
    let input = FileInput {
        file_id,
        module_path: Vec::new(),
        folder: String::new(),
        shared_error: None,
        ast,
    };
    let checked = check_loose_package(sm, all_diags, "main".to_string(), vec![input])?;
    Ok(CheckedLoose {
        user_module: checked.user_module,
        full_module: checked.full_module,
        env: checked.env,
        loaded_files: Vec::new(),
        warnings: checked.warnings,
        source_map: checked.source_map,
    })
}

fn check_loose_package(
    sm: SourceMap,
    all_diags: Vec<Diagnostic>,
    name: String,
    files: Vec<FileInput>,
) -> Result<CheckedPackages, CheckFailed> {
    let root = PackageInput {
        name,
        is_root: true,
        is_leaf: false,
        dependencies: HashMap::new(),
        files,
    };
    check_packages(sm, all_diags, Vec::new(), vec![root], 0, None)
}

/// The directory whose folders are the modules of a package: `src/` when
/// the package has one, the package directory otherwise.
fn source_dir(package_dir: &Path) -> PathBuf {
    let src_dir = package_dir.join("src");
    if src_dir.is_dir() {
        src_dir
    } else {
        package_dir.to_path_buf()
    }
}

/// A parsed file with the module it belongs to: the folders between the
/// source directory of its package and the file.
fn file_input(file_id: u32, package_dir: &Path, file_path: &Path, ast: Module) -> FileInput {
    file_input_in(
        &source_dir(package_dir),
        package_dir,
        file_id,
        file_path,
        ast,
    )
}

fn file_input_in(
    source_dir: &Path,
    package_dir: &Path,
    file_id: u32,
    file_path: &Path,
    ast: Module,
) -> FileInput {
    let folder = file_path.parent().unwrap_or(source_dir);
    let module_path: Vec<String> = folder
        .strip_prefix(source_dir)
        .map(|relative| {
            relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().to_string())
                .collect()
        })
        .unwrap_or_default();
    let shown_folder = folder
        .strip_prefix(package_dir)
        .unwrap_or(folder)
        .to_string_lossy()
        .replace('\\', "/");
    FileInput {
        file_id,
        module_path,
        folder: shown_folder,
        shared_error: None,
        ast,
    }
}

/// Loads a RustScript project rooted at `project_dir` (containing `rsc.toml`):
/// 1. Resolves dependencies (`pure` packages first, then `leaf` packages).
/// 2. Enforces that `"pure"` packages declare zero `Item::Capability` blocks.
/// 3. Loads `"leaf"` contracts (`contract.rsx`, deduplicating `Error`), builds missing
///    native `.so`/`.dylib`/`.dll` crates once via `cargo build --release`, and `dlopen`s them.
/// 4. Discovers nested `.rsx` modules under `src/`, typechecks, lowers to IR, and compiles bytecode.
pub fn load_project(project_dir: &Path) -> Result<LoadedProject, String> {
    let checked = match check_project_structured(project_dir) {
        Ok(c) => c,
        Err(Ok((sm, diags))) => return Err(render_diagnostics(&sm, &diags)),
        Err(Err(msg)) => return Err(msg),
    };

    let ir = lower_module(&checked.full_module, &checked.env);
    let program = Arc::new(compile_program(&ir));

    // 5. Resolve/build and `dlopen` the library of every leaf dependency.
    let mut loaded_leafs = Vec::with_capacity(checked.pending_leafs.len());
    for pending in checked.pending_leafs {
        let leaf_t0 = std::time::Instant::now();
        let leaf_cfg = pending.pkg.manifest.leaf_config();
        let leaf_name = pending.pkg.manifest.package.name.clone();
        let library_path =
            resolve_or_build_leaf_library(&pending.pkg.dir, &pending.pkg.manifest, &leaf_cfg)?;
        let (handle, interface) = open_leaf_library(&library_path, &leaf_name)?;
        let transport = if handle.invoke_wire.is_some() {
            LeafTransport::Wire
        } else {
            LeafTransport::Json
        };
        check_leaf_interface(&leaf_name, &pending, &library_path, interface)?;

        let capabilities = pending
            .handlers
            .iter()
            .filter(|handler| matches!(handler.side, NativeSide::Capability))
            .map(|handler| handler.vm_name.clone())
            .collect();
        let handlers = pending
            .handlers
            .into_iter()
            .map(|handler| {
                let method_ret_tys: HashMap<String, Ty> = checked
                    .env
                    .capabilities
                    .get(&handler.vm_name)
                    .map(|methods| {
                        methods
                            .iter()
                            .map(|(name, info)| (name.clone(), info.ret.clone()))
                            .collect()
                    })
                    .unwrap_or_default();
                let native = native_leaf_handler(
                    handle.clone(),
                    interface,
                    handler.side,
                    method_ret_tys,
                    handler.method_returns_result,
                    pending.fallback_returns_result,
                );
                (handler.vm_name, native)
            })
            .collect();
        let load_time_ms = leaf_t0.elapsed().as_secs_f64() * 1000.0;

        loaded_leafs.push(LoadedLeaf {
            package_name: leaf_name,
            dir: pending.pkg.dir,
            capabilities,
            contracts: pending.contracts,
            library_path,
            interface,
            transport,
            handlers,
            load_time_ms,
        });
    }

    Ok(LoadedProject {
        root_dir: checked.root_dir,
        manifest: checked.manifest,
        packages: checked.packages,
        user_module: checked.user_module,
        full_module: checked.full_module,
        env: checked.env,
        program,
        leafs: loaded_leafs,
        loaded_files: checked.loaded_files,
        warnings: checked.warnings,
        source_map: checked.source_map,
    })
}

fn resolve_deps_recursive(
    root_dir: &Path,
    pkg_dir: &Path,
    manifest: &Manifest,
    stack: &mut Vec<PathBuf>,
    graph: &mut ResolvedGraph,
) -> Result<(), String> {
    for (dep_name, dep_spec) in &manifest.dependencies {
        let det = dep_spec.as_detailed();
        let dep_dir = if let Some(rel_or_abs) = &det.path {
            let p = Path::new(rel_or_abs);
            if p.is_relative() {
                pkg_dir.join(p)
            } else {
                p.to_path_buf()
            }
        } else if let Some(git_url) = &det.git {
            let clone_root = root_dir.join(".rsc").join("deps").join(dep_name);
            if !clone_root.exists() {
                if let Some(parent) = clone_root.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("failed to create `{}`: {e}", parent.display()))?;
                }
                let mut spec = parse_git_spec(git_url)?;
                if let Some(tag) = &det.tag {
                    spec.tag = Some(tag.clone());
                } else if let Some(branch) = &det.branch {
                    spec.tag = Some(branch.clone());
                }
                clone_git_repo(&spec, &clone_root)?;
            }
            resolve_subpath(&clone_root, det.subpath.as_deref())?
        } else {
            return Err(format!(
                "dependency `{dep_name}` in `{}` must specify `path` or `git`",
                pkg_dir.display()
            ));
        };

        let canon_dep = canonical_or_self(&dep_dir);
        graph
            .dependency_dirs
            .insert((pkg_dir.to_path_buf(), dep_name.clone()), canon_dep.clone());
        if stack.contains(&canon_dep) {
            return Err(format!(
                "dependency cycle detected involving `{}`",
                canon_dep.display()
            ));
        }

        let dep_manifest = Manifest::from_dir(&canon_dep)?;

        if manifest.package.kind == PackageKind::Pure
            && dep_manifest.package.kind == PackageKind::Leaf
        {
            return Err(format!(
                "security error: pure package `{}` cannot depend on capability leaf `{}`",
                manifest.package.name, dep_manifest.package.name
            ));
        }

        if graph.visited.contains(&canon_dep) {
            continue;
        }

        stack.push(canon_dep.clone());
        resolve_deps_recursive(root_dir, &canon_dep, &dep_manifest, stack, graph)?;
        stack.pop();

        graph.visited.insert(canon_dep.clone());
        let resolved = ResolvedPackage {
            dir: canon_dep,
            manifest: dep_manifest.clone(),
        };
        match dep_manifest.package.kind {
            PackageKind::Pure => graph.pure_packages.push(resolved),
            PackageKind::Leaf => graph.leaf_packages.push(resolved),
            PackageKind::App => {
                return Err(format!(
                    "dependency `{}` has `kind = \"app\"`; dependencies must be `kind = \"pure\"` or `kind = \"leaf\"`",
                    dep_manifest.package.name
                ));
            }
        }
    }
    Ok(())
}

fn resolve_or_build_leaf_library(
    leaf_dir: &Path,
    manifest: &Manifest,
    leaf_cfg: &crate::manifest::LeafConfig,
) -> Result<PathBuf, String> {
    let release_dir = cargo_target_dir(leaf_dir).join("release");
    // Fast-path check using package name before parsing `Cargo.toml`.
    if leaf_cfg.crate_name.is_none() {
        let fast_name = shared_lib_filename(&manifest.package.name.replace('-', "_"));
        let fast_prebuilt = leaf_dir.join("prebuilt").join(&fast_name);
        if fast_prebuilt.is_file() {
            return Ok(fast_prebuilt);
        }
        let fast_release = release_dir.join(&fast_name);
        if fast_release.is_file() && !is_older_than_source(&fast_release, leaf_dir) {
            return Ok(fast_release);
        }
    }

    let crate_name = resolve_leaf_crate_name(leaf_dir, manifest, leaf_cfg)?;
    let lib_filename = shared_lib_filename(&crate_name);

    let prebuilt = leaf_dir.join("prebuilt").join(&lib_filename);
    if prebuilt.is_file() {
        return Ok(prebuilt);
    }

    let release_lib = release_dir.join(&lib_filename);
    if release_lib.is_file() && !is_older_than_source(&release_lib, leaf_dir) {
        return Ok(release_lib);
    }

    let cargo_toml = leaf_dir.join("Cargo.toml");
    if !cargo_toml.is_file() {
        return Err(format!(
            "leaf `{}` has no prebuilt library at `{}` and no `Cargo.toml` at `{}`",
            manifest.package.name,
            prebuilt.display(),
            cargo_toml.display()
        ));
    }

    let _guard = CARGO_BUILD_LOCK.lock().unwrap();
    // Re-check after acquiring lock in case another thread just built it.
    if release_lib.is_file() && !is_older_than_source(&release_lib, leaf_dir) {
        return Ok(release_lib);
    }

    let cargo_bin = find_cargo_binary();
    let mut cmd = Command::new(&cargo_bin);
    cmd.arg("build")
        .arg("--release")
        .arg("--message-format=json-render-diagnostics")
        .arg("--manifest-path")
        .arg(&cargo_toml);

    if let Some(augmented_path) = build_augmented_path() {
        cmd.env("PATH", augmented_path);
    }

    let output = cmd.output().map_err(|e| {
        format!(
            "failed to run `{}` to build leaf `{}`: {e}",
            cargo_bin.display(),
            manifest.package.name
        )
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "failed to build native leaf `{}` (`cargo build --release --manifest-path {}`):\n{}",
            manifest.package.name,
            cargo_toml.display(),
            stderr.trim()
        ));
    }

    match built_library(&output.stdout, &lib_filename) {
        Some(library) if library.is_file() => {
            mark_up_to_date(&library, leaf_dir);
            Ok(library)
        }
        _ => Err(format!(
            "built leaf `{}`, but cargo reported no library `{lib_filename}` (looked for it in `{}` too)",
            manifest.package.name,
            release_dir.display()
        )),
    }
}

/// The library `lib_filename` among the artifacts that
/// `cargo build --message-format=json` reported, wherever cargo put it.
fn built_library(stdout: &[u8], lib_filename: &str) -> Option<PathBuf> {
    String::from_utf8_lossy(stdout)
        .lines()
        .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
        .filter(|message| message["reason"] == "compiler-artifact")
        .filter_map(|message| message["filenames"].as_array().cloned())
        .flatten()
        .filter_map(|file| file.as_str().map(PathBuf::from))
        .rfind(|file| file.file_name().is_some_and(|name| name == lib_filename))
}

/// The target directory `cargo build` uses for the leaf: `CARGO_TARGET_DIR`,
/// `CARGO_BUILD_TARGET_DIR`, `build.target-dir` of the nearest
/// `.cargo/config.toml` above the working directory or of `CARGO_HOME`, else
/// `target/` of the leaf. A relative path is taken the way cargo takes it.
/// Where this guesses wrong (a leaf inside the workspace of another crate),
/// the build reports the real place.
fn cargo_target_dir(leaf_dir: &Path) -> PathBuf {
    let cwd = env::current_dir().unwrap_or_default();
    for variable in ["CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR"] {
        if let Some(dir) = env::var_os(variable).filter(|dir| !dir.is_empty()) {
            return cwd.join(dir);
        }
    }
    let cargo_home = env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")));
    let config_dirs = cwd
        .ancestors()
        .map(|dir| dir.join(".cargo"))
        .chain(cargo_home);
    for config_dir in config_dirs {
        for name in ["config.toml", "config"] {
            let Ok(raw) = fs::read_to_string(config_dir.join(name)) else {
                continue;
            };
            let Ok(config) = toml::from_str::<toml::Value>(&raw) else {
                continue;
            };
            if let Some(dir) = config
                .get("build")
                .and_then(|build| build.get("target-dir"))
                .and_then(|dir| dir.as_str())
            {
                return config_dir.parent().unwrap_or(&config_dir).join(dir);
            }
        }
    }
    leaf_dir.join("target")
}

/// A library that `cargo build` left in `target/` is rebuilt when what it was
/// built from changed after it: `Cargo.toml`, `Cargo.lock`, a file under
/// `src/`, or a source file that cargo listed in the `.d` file next to the
/// library, which names the files of path dependencies such as
/// `rsc-leaf-sdk`. Without a `Cargo.toml` there is nothing to build it from.
fn is_older_than_source(library: &Path, leaf_dir: &Path) -> bool {
    fn newest(path: &Path, latest: &mut Option<std::time::SystemTime>) {
        let Ok(meta) = fs::metadata(path) else {
            return;
        };
        if meta.is_dir() {
            if let Ok(entries) = fs::read_dir(path) {
                for entry in entries.filter_map(|entry| entry.ok()) {
                    newest(&entry.path(), latest);
                }
            }
        } else if let Ok(modified) = meta.modified()
            && latest.is_none_or(|latest| modified > latest)
        {
            *latest = Some(modified);
        }
    }

    let cargo_toml = leaf_dir.join("Cargo.toml");
    if !cargo_toml.is_file() {
        return false;
    }
    let Ok(built) = fs::metadata(library).and_then(|meta| meta.modified()) else {
        return false;
    };
    let mut latest = None;
    newest(&cargo_toml, &mut latest);
    newest(&leaf_dir.join("Cargo.lock"), &mut latest);
    newest(&leaf_dir.join("src"), &mut latest);
    for source in dep_info_sources(&library.with_extension("d")) {
        newest(&source, &mut latest);
    }
    latest.is_some_and(|latest| latest > built)
}

/// A build that found nothing to do leaves the library as old as it was, so
/// a touched `Cargo.lock` or source file would send every later run to cargo
/// again; the library is dated now once cargo has said it is current.
fn mark_up_to_date(library: &Path, leaf_dir: &Path) {
    if is_older_than_source(library, leaf_dir)
        && let Ok(file) = fs::File::options().write(true).open(library)
    {
        let _ = file.set_modified(std::time::SystemTime::now());
    }
}

/// The source files of the first rule of a dep-info file that `cargo build`
/// writes next to a library (`target: source source`, a space inside a path
/// escaped as `\ `); none when the file is missing.
fn dep_info_sources(dep_info: &Path) -> Vec<PathBuf> {
    let Ok(text) = fs::read_to_string(dep_info) else {
        return Vec::new();
    };
    let Some(rule) = text.lines().next() else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    let mut current = String::new();
    let mut chars = rule.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' if chars.peek() == Some(&' ') => current.push(chars.next().unwrap_or(' ')),
            ' ' => paths.push(std::mem::take(&mut current)),
            _ => current.push(c),
        }
    }
    paths.push(current);
    paths
        .into_iter()
        .filter(|path| !path.is_empty())
        .skip_while(|path| !path.ends_with(':'))
        .skip(1)
        .map(PathBuf::from)
        .collect()
}

fn resolve_leaf_crate_name(
    leaf_dir: &Path,
    manifest: &Manifest,
    leaf_cfg: &crate::manifest::LeafConfig,
) -> Result<String, String> {
    if let Some(explicit) = &leaf_cfg.crate_name {
        return Ok(explicit.replace('-', "_"));
    }
    let cargo_toml = leaf_dir.join("Cargo.toml");
    if cargo_toml.is_file() {
        let raw = fs::read_to_string(&cargo_toml)
            .map_err(|e| format!("failed to read `{}`: {e}", cargo_toml.display()))?;
        let parsed: toml::Value =
            toml::from_str(&raw).map_err(|e| format!("invalid `{}`: {e}", cargo_toml.display()))?;
        if let Some(lib_name) = parsed
            .get("lib")
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
        {
            return Ok(lib_name.replace('-', "_"));
        }
        if let Some(pkg_name) = parsed
            .get("package")
            .and_then(|v| v.get("name"))
            .and_then(|v| v.as_str())
        {
            return Ok(pkg_name.replace('-', "_"));
        }
    }
    Ok(manifest.package.name.replace('-', "_"))
}

fn shared_lib_filename(crate_name: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("lib{crate_name}.dylib")
    } else if cfg!(target_os = "windows") {
        format!("{crate_name}.dll")
    } else {
        format!("lib{crate_name}.so")
    }
}

fn find_cargo_binary() -> PathBuf {
    if let Some(cargo) = env::var_os("CARGO") {
        let p = PathBuf::from(cargo);
        if p.is_file() {
            return p;
        }
    }
    if let Some(home) = env::var_os("HOME") {
        let home_dir = PathBuf::from(home);
        let candidates = [
            home_dir.join(".local/share/mise/shims/cargo"),
            home_dir.join(".cargo/bin/cargo"),
        ];
        for cand in candidates {
            if cand.is_file() {
                return cand;
            }
        }
    }
    PathBuf::from("cargo")
}

fn build_augmented_path() -> Option<std::ffi::OsString> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Some(home) = env::var_os("HOME") {
        let home_dir = PathBuf::from(home);
        for extra in [
            home_dir.join(".local/share/mise/shims"),
            home_dir.join(".cargo/bin"),
        ] {
            if extra.is_dir() {
                paths.push(extra);
            }
        }
    }
    if let Some(existing) = env::var_os("PATH") {
        paths.extend(env::split_paths(&existing));
    }
    env::join_paths(paths).ok()
}

/// Loads the library of the leaf `leaf_name` and asks which interface of
/// `rsc-leaf-sdk` it speaks: 1 for a library without `rsc_leaf_interface`.
/// A library whose `rsc_leaf_wire` names the wire format of this `rsc` is
/// called through `rsc_leaf_invoke_wire`; any other through JSON.
fn open_leaf_library(
    library_path: &Path,
    leaf_name: &str,
) -> Result<(Arc<NativeLeafHandle>, u32), String> {
    // SAFETY: Loading a compiled Rust `cdylib` generated with `rsc_leaf_sdk::export_leaf!`.
    let lib = unsafe { Library::new(library_path) }.map_err(|e| {
        format!(
            "failed to load native leaf library `{}` of leaf `{leaf_name}`: {e}",
            library_path.display()
        )
    })?;

    // SAFETY: Verify symbol signatures at load time and retain `lib` in `NativeLeafHandle`.
    let (invoke, invoke_wire, free, interface) = unsafe {
        let invoke_sym = lib.get::<LeafInvokeFn>(b"rsc_leaf_invoke\0").map_err(|e| {
            format!(
                "leaf `{}` is missing `rsc_leaf_invoke` symbol: {e}",
                library_path.display()
            )
        })?;
        let free_sym = lib.get::<LeafFreeFn>(b"rsc_leaf_free\0").map_err(|e| {
            format!(
                "leaf `{}` is missing `rsc_leaf_free` symbol: {e}",
                library_path.display()
            )
        })?;
        let interface = match lib.get::<LeafInterfaceFn>(b"rsc_leaf_interface\0") {
            Ok(interface_sym) => (*interface_sym)(),
            Err(_) => 1,
        };
        let speaks_wire = lib
            .get::<LeafInterfaceFn>(b"rsc_leaf_wire\0")
            .is_ok_and(|wire_sym| (*wire_sym)() == LEAF_WIRE);
        let invoke_wire = if speaks_wire {
            lib.get::<LeafInvokeFn>(b"rsc_leaf_invoke_wire\0")
                .ok()
                .map(|sym| *sym)
        } else {
            None
        };
        (*invoke_sym, invoke_wire, *free_sym, interface)
    };

    Ok((
        Arc::new(NativeLeafHandle {
            _lib: lib,
            invoke,
            invoke_wire,
            free,
        }),
        interface,
    ))
}

/// A library can only answer what its interface has a way to ask for. One
/// that is older than its contract, or newer than this `rsc`, is an error
/// here and never a call that goes wrong.
fn check_leaf_interface(
    leaf_name: &str,
    pending: &PendingLeaf,
    library_path: &Path,
    interface: u32,
) -> Result<(), String> {
    if interface == 0 || interface > LEAF_INTERFACE {
        return Err(format!(
            "leaf `{leaf_name}`: its library `{}` speaks interface {interface} of `rsc-leaf-sdk`, and this `rsc` speaks interfaces 1 to {LEAF_INTERFACE}. Update `rsc`, or rebuild the leaf against the `rsc-leaf-sdk` of this `rsc`",
            library_path.display()
        ));
    }
    if interface >= 2 {
        return Ok(());
    }
    let functions = pending
        .handlers
        .iter()
        .any(|handler| matches!(handler.side, NativeSide::Functions { .. }));
    let capabilities = pending
        .handlers
        .iter()
        .filter(|handler| matches!(handler.side, NativeSide::Capability))
        .count();
    let needs = if functions {
        "declares functions outside a capability"
    } else if capabilities > 1 {
        "declares more than one capability"
    } else {
        return Ok(());
    };
    Err(format!(
        "leaf `{leaf_name}`: its contract {needs}, which a library reaches through interface {LEAF_INTERFACE} of `rsc-leaf-sdk`, but `{}` was built for interface 1. Export the leaf with `rsc_leaf_sdk::export_leaf! {{ functions: ..., capabilities: ... }}` of the current `rsc-leaf-sdk` and rebuild it (`cargo build --release --manifest-path {}`)",
        library_path.display(),
        pending.pkg.dir.join("Cargo.toml").display()
    ))
}

/// What the VM calls for one capability name: the methods of a capability
/// of the leaf, or the plain functions of one of its modules.
fn native_leaf_handler(
    handle: Arc<NativeLeafHandle>,
    interface: u32,
    side: NativeSide,
    method_ret_tys: HashMap<String, Ty>,
    method_returns_result: HashMap<String, bool>,
    fallback_returns_result: bool,
) -> HostCapabilityHandler {
    Arc::new(move |ctx, args| {
        // How the library is asked, and how a message names the call.
        let (target, shown) = match &side {
            NativeSide::Capability if interface < 2 => (
                ctx.method.to_string(),
                format!("{}.{}", ctx.cap, ctx.method),
            ),
            NativeSide::Capability => {
                let target = format!("{}.{}", ctx.cap, ctx.method);
                (target.clone(), target)
            }
            NativeSide::Functions { module, qualifier } => (
                if module.is_empty() {
                    ctx.method.to_string()
                } else {
                    format!("{module}::{}", ctx.method)
                },
                format!("{qualifier}::{}", ctx.method),
            ),
        };

        let raw_ret_ty = method_ret_tys.get(ctx.method);
        let resolved_ret_ty = raw_ret_ty.map(|t| substitute_type_arg(t, ctx.type_arg));
        let is_result_method = resolved_ret_ty
            .as_ref()
            .map(|t| matches!(t, Ty::Result(_, _)))
            .unwrap_or_else(|| {
                method_returns_result
                    .get(ctx.method)
                    .copied()
                    .unwrap_or(fallback_returns_result)
            });
        let target_ty = match &resolved_ret_ty {
            Some(Ty::Result(ok_ty, _)) => ok_ty.as_ref().clone(),
            Some(other) => other.clone(),
            None => Ty::Dynamic,
        };

        let reply = match handle.invoke_wire {
            Some(invoke_wire) => call_over_wire(&handle, invoke_wire, &target, args, ctx, &shown)?
                .map(|value| {
                    leaf_value_to_rsc(&value, &target_ty, ctx.program, ctx.field_defaults)
                }),
            None => call_over_json(&handle, &target, args, ctx, &shown)?.map(|value| {
                json_value_to_rsc(&value, &target_ty, ctx.program, ctx.field_defaults)
            }),
        };

        match reply {
            Ok(decoded) => {
                let decoded = decoded
                    .map_err(|e| format!("failed to decode return value from `{shown}`: {e}"))?;
                if is_result_method {
                    Ok(Value::Result {
                        is_ok: true,
                        val: Box::new(decoded),
                    })
                } else {
                    Ok(decoded)
                }
            }
            Err((msg, kind)) => {
                if is_result_method {
                    let err_val = match &resolved_ret_ty {
                        Some(Ty::Result(_, err_ty)) if matches!(err_ty.as_ref(), Ty::String) => {
                            Value::String(Arc::new(msg))
                        }
                        _ => rsc_vm::std_error_value(msg, kind),
                    };
                    Ok(Value::Result {
                        is_ok: false,
                        val: Box::new(err_val),
                    })
                } else {
                    Err(format!("{shown}: {msg}"))
                }
            }
        }
    })
}

/// What the library answered: its value, or the message and `ErrorKind` of
/// its error.
type LeafReply<T> = Result<T, (String, &'static str)>;

/// Calls the library through `rsc_leaf_invoke_wire`. The reply is read from
/// the buffer of the library before it is freed.
fn call_over_wire(
    handle: &NativeLeafHandle,
    invoke_wire: LeafInvokeFn,
    target: &str,
    args: &[Value],
    ctx: &rsc_vm::CapabilityCallCtx<'_>,
    shown: &str,
) -> Result<LeafReply<rsc_leaf_sdk::LeafValue>, String> {
    let mut writer = wire::Writer::new();
    writer.list(args.len());
    for arg in args {
        arg.write_wire(&mut writer, &ctx.program.enums)?;
    }
    let wire_args = writer.into_bytes();

    // SAFETY: `target` and `wire_args` remain valid for the duration of the
    // call, and `buf` is read before it is freed via `handle.free`.
    let reply = unsafe {
        let buf = invoke_wire(
            target.as_ptr(),
            target.len(),
            wire_args.as_ptr(),
            wire_args.len(),
        );
        let bytes = if buf.ptr.is_null() || buf.len == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(buf.ptr, buf.len)
        };
        let reply = wire::decode_reply(bytes);
        (handle.free)(buf);
        reply
    };
    match reply.map_err(|e| format!("leaf `{shown}` returned an invalid wire reply: {e}"))? {
        Ok(value) => Ok(Ok(value)),
        Err(LeafError { message, kind }) => Ok(Err((message, wire_error_kind(kind)))),
    }
}

/// Calls a library built before the wire format through `rsc_leaf_invoke`,
/// with JSON.
fn call_over_json(
    handle: &NativeLeafHandle,
    target: &str,
    args: &[Value],
    ctx: &rsc_vm::CapabilityCallCtx<'_>,
    shown: &str,
) -> Result<LeafReply<serde_json::Value>, String> {
    let mut json_args = String::from("[");
    for (i, arg) in args.iter().enumerate() {
        if i > 0 {
            json_args.push(',');
        }
        json_args.push_str(&arg.to_json(&ctx.program.enums)?);
    }
    json_args.push(']');

    // SAFETY: `target` and `json_args` remain valid for the duration of the
    // call, and `buf` is read before it is freed via `handle.free`.
    let envelope = unsafe {
        let buf = (handle.invoke)(
            target.as_ptr(),
            target.len(),
            json_args.as_ptr(),
            json_args.len(),
        );
        let bytes = if buf.ptr.is_null() || buf.len == 0 {
            &[][..]
        } else {
            std::slice::from_raw_parts(buf.ptr, buf.len)
        };
        let envelope = serde_json::from_slice::<serde_json::Value>(bytes);
        (handle.free)(buf);
        envelope
    }
    .map_err(|e| format!("leaf `{shown}` returned invalid JSON envelope: {e}"))?;
    let Some(obj) = envelope.as_object() else {
        return Err(format!("leaf `{shown}` returned non-object JSON envelope"));
    };
    if let Some(ok_json) = obj.get("ok") {
        Ok(Ok(ok_json.clone()))
    } else if let Some(err_json) = obj.get("err") {
        let msg = err_json
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| err_json.to_string());
        Ok(Err((msg, reply_error_kind(obj))))
    } else {
        Err(format!(
            "leaf `{shown}` JSON envelope missing `ok` or `err` key"
        ))
    }
}

/// The `ErrorKind` of the VM for one of a wire reply.
fn wire_error_kind(kind: rsc_leaf_sdk::ErrorKind) -> &'static str {
    match kind {
        rsc_leaf_sdk::ErrorKind::Invalid => rsc_vm::ERROR_KIND_INVALID,
        rsc_leaf_sdk::ErrorKind::NotFound => rsc_vm::ERROR_KIND_NOT_FOUND,
        rsc_leaf_sdk::ErrorKind::Conflict => rsc_vm::ERROR_KIND_CONFLICT,
        rsc_leaf_sdk::ErrorKind::Internal => rsc_vm::ERROR_KIND_INTERNAL,
    }
}

/// The `ErrorKind` of an `err` reply: its `kind`, or `Internal` for a reply
/// without one (a library built before replies carried it) or with a kind
/// this `rsc` does not know.
fn reply_error_kind(reply: &serde_json::Map<String, serde_json::Value>) -> &'static str {
    match reply.get("kind").and_then(|kind| kind.as_str()) {
        Some("Invalid") => rsc_vm::ERROR_KIND_INVALID,
        Some("NotFound") => rsc_vm::ERROR_KIND_NOT_FOUND,
        Some("Conflict") => rsc_vm::ERROR_KIND_CONFLICT,
        _ => rsc_vm::ERROR_KIND_INTERNAL,
    }
}

fn substitute_type_arg(ty: &Ty, type_arg: Option<&Ty>) -> Ty {
    let Some(arg) = type_arg else {
        return ty.clone();
    };
    match ty {
        Ty::Param(_) => arg.clone(),
        Ty::List(inner) => Ty::List(Box::new(substitute_type_arg(inner, Some(arg)))),
        Ty::Option(inner) => Ty::Option(Box::new(substitute_type_arg(inner, Some(arg)))),
        Ty::Map(k, v) => Ty::Map(
            Box::new(substitute_type_arg(k, Some(arg))),
            Box::new(substitute_type_arg(v, Some(arg))),
        ),
        Ty::Result(ok, err) => Ty::Result(
            Box::new(substitute_type_arg(ok, Some(arg))),
            Box::new(substitute_type_arg(err, Some(arg))),
        ),
        Ty::Tuple(elems) => Ty::Tuple(
            elems
                .iter()
                .map(|e| substitute_type_arg(e, Some(arg)))
                .collect(),
        ),
        other => other.clone(),
    }
}

fn fn_sig_returns_result(sig: &FnSig) -> bool {
    matches!(
        &sig.return_type,
        Some(TypeExpr::Named { name, .. }) if name == "Result"
    )
}

/// The span of a top-level `struct Error` or `enum Error` of `module`.
fn own_error_span(module: &Module) -> Option<Span> {
    module.items.iter().find_map(|item| match item {
        Item::Struct(decl) if decl.name == "Error" => Some(decl.span),
        Item::Enum(decl) if decl.name == "Error" => Some(decl.span),
        _ => None,
    })
}

/// The first standard module `module` imports whose functions return the
/// standard `Error`, as its `use` line writes it.
fn standard_error_import(module: &Module) -> Option<String> {
    module.items.iter().find_map(|item| match item {
        Item::Use(import) if STD_MODULES_WITH_ERROR.contains(&import.path.join("/").as_str()) => {
            Some(import.path.join("/"))
        }
        _ => None,
    })
}

fn own_error_help(module: Option<&str>) -> String {
    let returned_by = match module {
        Some(module) => format!("`{module}` returns"),
        None => "the leafs return".to_string(),
    };
    format!(
        "rename your type, for example to `AppError`: {returned_by} the standard `Error` (`pub struct Error {{ pub message: String }}`), and a module sees one type of a name"
    )
}

/// The leafs and the standard modules build one `Error`: a module that
/// declares its own `Error` and imports one of them would see two types of
/// one name. So would the root module, whose names every module shares,
/// next to any module that imports one.
fn own_error_clashes(packages: &[PackageInput], uses_leaf_error: bool) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let mut root_error = None;
    let mut importing: Option<(&str, String)> = None;
    for package in packages.iter().filter(|package| !package.is_leaf) {
        let mut modules: Vec<(&Vec<String>, Vec<&FileInput>)> = Vec::new();
        for file in &package.files {
            match modules
                .iter_mut()
                .find(|(path, _)| **path == file.module_path)
            {
                Some((_, files)) => files.push(file),
                None => modules.push((&file.module_path, vec![file])),
            }
        }
        for (path, files) in modules {
            let declared = files.iter().find_map(|file| own_error_span(&file.ast));
            let imported = files
                .iter()
                .find_map(|file| Some((file.folder.as_str(), standard_error_import(&file.ast)?)));
            if importing.is_none() {
                importing.clone_from(&imported);
            }
            match (declared, imported) {
                (Some(span), Some((_, module))) => found.push(
                    Diagnostic::error(
                        "imports",
                        "this module declares its own `Error`, but the standard modules it imports return the standard `Error`",
                        span,
                    )
                    .with_help(own_error_help(Some(&module))),
                ),
                (Some(span), None) if package.is_root && path.is_empty() => {
                    root_error = Some(span);
                }
                _ => {}
            }
        }
    }
    if let Some(span) = root_error {
        let (message, module) = match importing {
            Some((folder, module)) => (
                format!(
                    "the root module declares its own `Error`, but `{folder}` imports a standard module that returns the standard `Error`"
                ),
                Some(module),
            ),
            None if uses_leaf_error => (
                "the root module declares its own `Error`, but the leafs of this project return the standard `Error`".to_string(),
                None,
            ),
            None => return found,
        };
        found.push(
            Diagnostic::error("imports", message, span)
                .with_help(own_error_help(module.as_deref())),
        );
    }
    found
}

fn is_error_type_item(item: &Item) -> bool {
    match item {
        Item::Struct(s) => s.name == "Error",
        Item::Enum(e) => e.name == "Error",
        _ => false,
    }
}

fn parse_file_with_id(
    sm: &mut SourceMap,
    path: &Path,
) -> Result<(u32, Module, Vec<Diagnostic>), String> {
    let src = fs::read_to_string(path)
        .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
    let fid = sm.add_file(path.to_string_lossy().to_string(), &src);
    let (module, diagnostics) = parse_source(fid, &src);
    Ok((fid, module, diagnostics))
}

fn render_diagnostics(sm: &SourceMap, diags: &[Diagnostic]) -> String {
    let mut out = String::new();
    for d in diags {
        out.push_str(&sm.render(d));
        out.push('\n');
    }
    out
}

fn collect_package_rsx_files(pkg_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    collect_rsx_recursive(&source_dir(pkg_dir), &mut out)?;
    out.sort();
    Ok(out)
}

fn collect_root_rsx_files(root_dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    collect_rsx_recursive(&source_dir(root_dir), &mut out)?;
    out.sort();
    Ok(out)
}

fn collect_rsx_recursive(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.exists() {
        return Err(format!("directory `{}` does not exist", dir.display()));
    }
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("failed to read `{}`: {e}", dir.display()))?
        .filter_map(|e| e.ok())
        .collect();
    entries.sort_by_key(|e| e.path());

    for entry in entries {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || matches!(name, "target" | "node_modules" | "prebuilt") {
            continue;
        }
        if path.is_dir() {
            collect_rsx_recursive(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("rsx") {
            out.push(path);
        }
    }
    Ok(())
}

fn canonical_or_self(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(handlers: &[(&str, NativeSide)]) -> PendingLeaf {
        let manifest =
            Manifest::parse("[package]\nname = \"slugs\"\nversion = \"0.1.0\"\nkind = \"leaf\"\n")
                .unwrap();
        PendingLeaf {
            pkg: ResolvedPackage {
                dir: PathBuf::from("/leafs/slugs"),
                manifest,
            },
            contracts: Vec::new(),
            handlers: handlers
                .iter()
                .map(|(name, side)| PendingHandler {
                    vm_name: name.to_string(),
                    side: side.clone(),
                    method_returns_result: HashMap::new(),
                })
                .collect(),
            fallback_returns_result: false,
        }
    }

    fn functions() -> NativeSide {
        NativeSide::Functions {
            module: String::new(),
            qualifier: "slugs".to_string(),
        }
    }

    fn interface_error(handlers: &[(&str, NativeSide)], interface: u32) -> Option<String> {
        check_leaf_interface(
            "slugs",
            &pending(handlers),
            Path::new("/leafs/slugs/target/release/libslugs.so"),
            interface,
        )
        .err()
    }

    #[test]
    fn library_of_interface_1_answers_one_capability() {
        assert_eq!(
            interface_error(&[("Slug", NativeSide::Capability)], 1),
            None
        );
    }

    #[test]
    fn library_of_interface_1_cannot_answer_a_plain_function() {
        assert_eq!(
            interface_error(&[("native", functions())], 1),
            Some("leaf `slugs`: its contract declares functions outside a capability, which a library reaches through interface 2 of `rsc-leaf-sdk`, but `/leafs/slugs/target/release/libslugs.so` was built for interface 1. Export the leaf with `rsc_leaf_sdk::export_leaf! { functions: ..., capabilities: ... }` of the current `rsc-leaf-sdk` and rebuild it (`cargo build --release --manifest-path /leafs/slugs/Cargo.toml`)".to_string())
        );
    }

    #[test]
    fn library_of_interface_1_cannot_answer_two_capabilities() {
        let error = interface_error(
            &[
                ("Slug", NativeSide::Capability),
                ("History", NativeSide::Capability),
            ],
            1,
        )
        .unwrap();

        assert!(
            error.starts_with("leaf `slugs`: its contract declares more than one capability, which a library reaches through interface 2"),
            "{error}"
        );
    }

    #[test]
    fn library_of_the_current_interface_answers_functions_and_capabilities() {
        assert_eq!(
            interface_error(
                &[
                    ("native", functions()),
                    ("Slug", NativeSide::Capability),
                    ("History", NativeSide::Capability)
                ],
                LEAF_INTERFACE
            ),
            None
        );
    }

    #[test]
    fn library_of_a_newer_interface_is_an_error_that_names_both() {
        assert_eq!(
            interface_error(&[("Slug", NativeSide::Capability)], 3),
            Some("leaf `slugs`: its library `/leafs/slugs/target/release/libslugs.so` speaks interface 3 of `rsc-leaf-sdk`, and this `rsc` speaks interfaces 1 to 2. Update `rsc`, or rebuild the leaf against the `rsc-leaf-sdk` of this `rsc`".to_string())
        );
    }

    #[test]
    fn contract_next_to_the_root_contract_is_a_module() {
        let dir = std::env::temp_dir().join(format!("rsc_leaf_contracts_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("contract/store")).unwrap();
        for file in [
            "contract.rsx",
            "contract/query.rsx",
            "contract/store/rows.rsx",
        ] {
            fs::write(dir.join(file), "").unwrap();
        }

        let found: Vec<(String, Vec<String>)> = leaf_contracts(&dir, &LeafConfig::default())
            .unwrap()
            .into_iter()
            .map(|contract| (contract.shown, contract.module_path))
            .collect();
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(
            found,
            vec![
                ("contract.rsx".to_string(), vec![]),
                ("contract/query.rsx".to_string(), vec!["query".to_string()]),
                (
                    "contract/store/rows.rsx".to_string(),
                    vec!["store".to_string(), "rows".to_string()]
                ),
            ]
        );
    }

    fn kind_of_reply(reply: serde_json::Value) -> &'static str {
        reply_error_kind(reply.as_object().unwrap())
    }

    #[test]
    fn reply_with_a_kind_is_an_error_of_that_kind() {
        assert_eq!(
            kind_of_reply(serde_json::json!({ "err": "gone", "kind": "NotFound" })),
            rsc_vm::ERROR_KIND_NOT_FOUND
        );
    }

    #[test]
    fn reply_without_a_kind_or_with_an_unknown_one_is_internal() {
        assert_eq!(
            (
                kind_of_reply(serde_json::json!({ "err": "boom" })),
                kind_of_reply(serde_json::json!({ "err": "boom", "kind": "Gone" }))
            ),
            (rsc_vm::ERROR_KIND_INTERNAL, rsc_vm::ERROR_KIND_INTERNAL)
        );
    }

    fn built_leaf(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = std::env::temp_dir().join(format!("rsc_stale_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let leaf_dir = root.join("leaf");
        let dependency = root.join("sdk").join("lib.rs");
        fs::create_dir_all(leaf_dir.join("src")).unwrap();
        fs::create_dir_all(dependency.parent().unwrap()).unwrap();
        fs::write(leaf_dir.join("Cargo.toml"), "[package]\nname = \"leaf\"\n").unwrap();
        fs::write(leaf_dir.join("src").join("lib.rs"), "").unwrap();
        fs::write(&dependency, "").unwrap();
        let release = leaf_dir.join("target").join("release");
        fs::create_dir_all(&release).unwrap();
        let library = release.join("libleaf.dylib");
        fs::write(&library, "").unwrap();
        fs::write(
            release.join("libleaf.d"),
            format!("{}: {}\n", library.display(), dependency.display()),
        )
        .unwrap();
        let built = std::time::SystemTime::now() - std::time::Duration::from_secs(60);
        for file in [
            leaf_dir.join("Cargo.toml"),
            leaf_dir.join("src").join("lib.rs"),
            dependency.clone(),
        ] {
            fs::File::options()
                .write(true)
                .open(&file)
                .unwrap()
                .set_modified(built - std::time::Duration::from_secs(60))
                .unwrap();
        }
        fs::File::options()
            .write(true)
            .open(&library)
            .unwrap()
            .set_modified(built)
            .unwrap();
        (leaf_dir, library, dependency)
    }

    fn touch(file: &Path) {
        fs::File::options()
            .write(true)
            .open(file)
            .unwrap()
            .set_modified(std::time::SystemTime::now())
            .unwrap();
    }

    #[test]
    fn a_built_leaf_is_kept_while_nothing_it_was_built_from_changed() {
        let (leaf_dir, library, _) = built_leaf("kept");

        assert!(!is_older_than_source(&library, &leaf_dir));
    }

    #[test]
    fn a_built_leaf_is_rebuilt_when_a_path_dependency_changed() {
        let (leaf_dir, library, dependency) = built_leaf("dependency");
        touch(&dependency);

        assert!(is_older_than_source(&library, &leaf_dir));
    }

    #[test]
    fn a_leaf_cargo_found_current_is_not_rebuilt_on_the_next_run() {
        let (leaf_dir, library, dependency) = built_leaf("current");
        touch(&dependency);
        mark_up_to_date(&library, &leaf_dir);

        assert!(!is_older_than_source(&library, &leaf_dir));
    }

    #[test]
    fn a_built_leaf_is_rebuilt_when_its_lock_file_changed() {
        let (leaf_dir, library, _) = built_leaf("lock");
        fs::write(leaf_dir.join("Cargo.lock"), "").unwrap();

        assert!(is_older_than_source(&library, &leaf_dir));
    }
}

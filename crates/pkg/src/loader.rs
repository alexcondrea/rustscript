//! Dependency resolver, pure-package security verifier, native Leaf builder,
//! and `dlopen` (`libloading`) capability plugin loader.

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use libloading::Library;
use rsc_diagnostics::{Diagnostic, SourceMap, Span};
use rsc_ir::{Ty, lower_module};
use rsc_leaf_sdk::RscBuf;
use rsc_leafs::json::json_value_to_rsc;
use rsc_leafs::{
    Export, SqlState, check_imports, check_package_imports, exports_of, preamble_for_imports,
};
use rsc_parser::ast::{FnSig, Item, Module, TypeExpr};
use rsc_parser::parse_source;
use rsc_typeck::{TypeEnv, check_module};
use rsc_vm::{CompiledProgram, HostCapabilityHandler, StructVal, Value, Vm, compile_program};

use crate::manifest::{Manifest, PackageKind, clone_git_repo, parse_git_spec, resolve_subpath};
use crate::modules::{Dependency, FileInput, PackageInput, resolve};

static CARGO_BUILD_LOCK: Mutex<()> = Mutex::new(());

type LeafInvokeFn = unsafe extern "C" fn(*const u8, usize, *const u8, usize) -> RscBuf;
type LeafFreeFn = unsafe extern "C" fn(RscBuf);

struct NativeLeafHandle {
    _lib: Library,
    invoke: LeafInvokeFn,
    free: LeafFreeFn,
}

// SAFETY: `libloading::Library` is `Send + Sync` on supported platforms, and
// `LeafInvokeFn` / `LeafFreeFn` are plain `extern "C"` function pointers.
unsafe impl Send for NativeLeafHandle {}
unsafe impl Sync for NativeLeafHandle {}

/// A loaded external native Capability Leaf backed by a dynamically loaded shared library.
#[derive(Clone)]
pub struct LoadedLeaf {
    pub package_name: String,
    pub capability: String,
    pub library_path: PathBuf,
    pub handler: HostCapabilityHandler,
    pub load_time_ms: f64,
}

impl std::fmt::Debug for LoadedLeaf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedLeaf")
            .field("package_name", &self.package_name)
            .field("capability", &self.capability)
            .field("library_path", &self.library_path)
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
}

impl LoadedProject {
    /// Registers all dynamically loaded external Capability Leafs onto `vm`.
    pub fn attach_leafs(&self, vm: &mut Vm) {
        for leaf in &self.leafs {
            vm.register_capability(leaf.capability.clone(), leaf.handler.clone());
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

impl ResolvedGraph {
    /// What each dependency of the package in `package_dir` declares, under
    /// the name the package gives it in its `rsc.toml`.
    fn dependency_exports(
        &self,
        package_dir: &Path,
        manifest: &Manifest,
        exports_by_dir: &HashMap<PathBuf, Vec<Export>>,
    ) -> HashMap<String, Vec<Export>> {
        manifest
            .dependencies
            .keys()
            .filter_map(|name| {
                let dir = self
                    .dependency_dirs
                    .get(&(package_dir.to_path_buf(), name.clone()))?;
                Some((name.clone(), exports_by_dir.get(dir)?.clone()))
            })
            .collect()
    }
}

struct PendingLeaf {
    pkg: ResolvedPackage,
    cap_name: String,
    fallback_returns_result: bool,
    method_returns_result: HashMap<String, bool>,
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

    // 1. Load `"leaf"` contracts and inspect method return signatures. What a
    // contract declares is known under its own name in every module.
    let mut leaf_items: Vec<Item> = Vec::new();
    let mut pending_leafs: Vec<PendingLeaf> = Vec::new();
    let mut declared_error_in_leaf = false;
    let mut leaf_exports: HashMap<PathBuf, Vec<Export>> = HashMap::new();
    let mut leaf_imports: Vec<(PathBuf, Manifest, Module)> = Vec::new();

    for leaf_pkg in &graph.leaf_packages {
        let Some(leaf_cfg) = &leaf_pkg.manifest.leaf else {
            return Err(Err(format!(
                "leaf package `{}` is missing `[leaf]` configuration",
                leaf_pkg.manifest.package.name
            )));
        };
        let contract_path = leaf_pkg.dir.join(&leaf_cfg.contract);
        if !contract_path.exists() {
            return Err(Err(format!(
                "leaf package `{}` contract `{}` not found",
                leaf_pkg.manifest.package.name,
                contract_path.display()
            )));
        }
        loaded_files.push(contract_path.clone());
        let (contract_mod, c_diags) = parse_file(&mut sm, &contract_path).map_err(Err)?;
        all_diags.extend(c_diags);
        import_diags.extend(check_imports(
            &contract_mod,
            &declared_packages(&leaf_pkg.manifest),
        ));
        leaf_exports
            .entry(leaf_pkg.dir.clone())
            .or_default()
            .extend(exports_of(&contract_mod.items));
        leaf_imports.push((
            leaf_pkg.dir.clone(),
            leaf_pkg.manifest.clone(),
            use_lines(&contract_mod),
        ));

        let mut method_returns_result = HashMap::new();
        let mut found_cap = false;

        for item in contract_mod.items {
            match &item {
                Item::Struct(s) if s.name == "Error" => {
                    if declared_error_in_leaf {
                        continue;
                    }
                    declared_error_in_leaf = true;
                }
                Item::Enum(e) if e.name == "Error" => {
                    if declared_error_in_leaf {
                        continue;
                    }
                    declared_error_in_leaf = true;
                }
                Item::Capability(cap) if cap.name == leaf_cfg.capability => {
                    found_cap = true;
                    for m in &cap.methods {
                        method_returns_result.insert(m.name.clone(), fn_sig_returns_result(m));
                    }
                }
                _ => {}
            }
            if !matches!(item, Item::Test(_)) {
                leaf_items.push(item);
            }
        }

        if !found_cap && all_diags.is_empty() {
            return Err(Err(format!(
                "leaf package `{}` contract `{}` does not declare `capability {}`",
                leaf_pkg.manifest.package.name,
                contract_path.display(),
                leaf_cfg.capability
            )));
        }

        pending_leafs.push(PendingLeaf {
            pkg: leaf_pkg.clone(),
            cap_name: leaf_cfg.capability.clone(),
            fallback_returns_result: leaf_cfg.returns_result.unwrap_or(false),
            method_returns_result,
        });
    }
    for (package_dir, manifest, imports) in &leaf_imports {
        let packages = graph.dependency_exports(package_dir, manifest, &leaf_exports);
        import_diags.extend(check_package_imports(imports, &packages));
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
    let package_index: HashMap<&Path, usize> = graph
        .pure_packages
        .iter()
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
                let dependency = match package_index.get(dir.as_path()) {
                    Some(index) => Dependency::Pure(*index),
                    None => Dependency::Leaf(leaf_exports.get(dir)?.clone()),
                };
                Some((name.clone(), dependency))
            })
            .collect::<HashMap<String, Dependency>>()
    };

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

    if !all_diags.is_empty() {
        return Err(Ok((sm, all_diags)));
    }

    // 3. Give the functions and types of every module their internal names.
    let mut resolution = resolve(packages).map_err(Err)?;
    import_diags.append(&mut resolution.diagnostics);
    let mut resolved = std::mem::take(&mut resolution.items).into_iter();
    let user_items: Vec<Item> = resolved.next().unwrap_or_default();
    let pure_items: Vec<Item> = resolved
        .flatten()
        .filter(|item| !matches!(item, Item::Test(_)))
        .collect();

    let user_declares_error =
        user_items.iter().any(is_error_type_item) || pure_items.iter().any(is_error_type_item);

    // Deduplicate `Error` across leaf contracts if user/pure code already declared it.
    if user_declares_error {
        leaf_items.retain(|item| !is_error_type_item(item));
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
        let (std_mod, std_diags) = parse_source(std_fid, &preamble_src);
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

    let (env, tc_diags) = check_module(&full_module);
    import_diags.extend(
        tc_diags
            .into_iter()
            .map(|diagnostic| resolution.explain(diagnostic)),
    );
    if !import_diags.is_empty() {
        // The module rules and the type checker report into one list: show
        // it in the order of the files and lines.
        import_diags.sort_by_key(|diagnostic| (diagnostic.span.file_id, diagnostic.span.start));
        return Err(Ok((sm, import_diags)));
    }

    Ok(CheckedProject {
        root_dir,
        manifest: root_manifest,
        packages: layouts,
        user_module,
        full_module,
        env,
        loaded_files,
        pending_leafs,
    })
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
    let source_dir = source_dir(package_dir);
    let folder = file_path.parent().unwrap_or(&source_dir);
    let module_path: Vec<String> = folder
        .strip_prefix(&source_dir)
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
        ast,
    }
}

/// The `use` lines of `module` as a module of their own.
fn use_lines(module: &Module) -> Module {
    Module {
        items: module
            .items
            .iter()
            .filter(|item| matches!(item, Item::Use(_)))
            .cloned()
            .collect(),
        span: module.span,
    }
}

/// The names a file of the package may import with `use`: the keys under
/// `[dependencies]` of its own `rsc.toml`.
fn declared_packages(manifest: &Manifest) -> Vec<String> {
    manifest.dependencies.keys().cloned().collect()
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

    // 5. Resolve/build and `dlopen` native shared libraries for all Leaf dependencies.
    let mut loaded_leafs = Vec::with_capacity(checked.pending_leafs.len());
    for pending in checked.pending_leafs {
        let leaf_t0 = std::time::Instant::now();
        let leaf_cfg = pending
            .pkg
            .manifest
            .leaf
            .as_ref()
            .expect("validated leaf config");
        let library_path =
            resolve_or_build_leaf_library(&pending.pkg.dir, &pending.pkg.manifest, leaf_cfg)?;

        let method_ret_tys: HashMap<String, Ty> = checked
            .env
            .capabilities
            .get(&pending.cap_name)
            .map(|methods| {
                methods
                    .iter()
                    .map(|(name, info)| (name.clone(), info.ret.clone()))
                    .collect()
            })
            .unwrap_or_default();

        let handler = load_native_leaf_handler(
            &library_path,
            &pending.cap_name,
            method_ret_tys,
            pending.method_returns_result,
            pending.fallback_returns_result,
        )?;
        let load_time_ms = leaf_t0.elapsed().as_secs_f64() * 1000.0;

        loaded_leafs.push(LoadedLeaf {
            package_name: pending.pkg.manifest.package.name,
            capability: pending.cap_name,
            library_path,
            handler,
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
    // Fast-path check using package name before parsing `Cargo.toml`.
    if leaf_cfg.crate_name.is_none() {
        let fast_name = shared_lib_filename(&manifest.package.name.replace('-', "_"));
        let fast_prebuilt = leaf_dir.join("prebuilt").join(&fast_name);
        if fast_prebuilt.is_file() {
            return Ok(fast_prebuilt);
        }
        let fast_release = leaf_dir.join("target").join("release").join(&fast_name);
        if fast_release.is_file() {
            return Ok(fast_release);
        }
    }

    let crate_name = resolve_leaf_crate_name(leaf_dir, manifest, leaf_cfg)?;
    let lib_filename = shared_lib_filename(&crate_name);

    let prebuilt = leaf_dir.join("prebuilt").join(&lib_filename);
    if prebuilt.is_file() {
        return Ok(prebuilt);
    }

    let release_lib = leaf_dir.join("target").join("release").join(&lib_filename);
    if release_lib.is_file() {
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
    if release_lib.is_file() {
        return Ok(release_lib);
    }

    let cargo_bin = find_cargo_binary();
    let mut cmd = Command::new(&cargo_bin);
    cmd.arg("build")
        .arg("--release")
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

    if !release_lib.is_file() {
        return Err(format!(
            "built leaf `{}`, but expected shared library was not produced at `{}`",
            manifest.package.name,
            release_lib.display()
        ));
    }
    Ok(release_lib)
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

fn load_native_leaf_handler(
    library_path: &Path,
    cap_name: &str,
    method_ret_tys: HashMap<String, Ty>,
    method_returns_result: HashMap<String, bool>,
    fallback_returns_result: bool,
) -> Result<HostCapabilityHandler, String> {
    // SAFETY: Loading a compiled Rust `cdylib` generated with `rsc_leaf_sdk::export_leaf!`.
    let lib = unsafe { Library::new(library_path) }.map_err(|e| {
        format!(
            "failed to load native leaf library `{}` for capability `{cap_name}`: {e}",
            library_path.display()
        )
    })?;

    // SAFETY: Verify symbol signatures at load time and retain `lib` in `NativeLeafHandle`.
    let (invoke, free) = unsafe {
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
        (*invoke_sym, *free_sym)
    };

    let handle = Arc::new(NativeLeafHandle {
        _lib: lib,
        invoke,
        free,
    });

    Ok(Arc::new(move |ctx, args| {
        let mut json_args = String::from("[");
        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                json_args.push(',');
            }
            json_args.push_str(&arg.to_json());
        }
        json_args.push(']');

        // SAFETY: `ctx.method` and `json_args` remain valid for the duration of the call,
        // and `buf` is immediately copied and freed via `handle.free`.
        let out_bytes = unsafe {
            let buf = (handle.invoke)(
                ctx.method.as_ptr(),
                ctx.method.len(),
                json_args.as_ptr(),
                json_args.len(),
            );
            let copied = if buf.ptr.is_null() || buf.len == 0 {
                Vec::new()
            } else {
                std::slice::from_raw_parts(buf.ptr, buf.len).to_vec()
            };
            (handle.free)(buf);
            copied
        };

        let envelope: serde_json::Value = serde_json::from_slice(&out_bytes).map_err(|e| {
            format!(
                "leaf `{}.{}` returned invalid JSON envelope: {e}",
                ctx.cap, ctx.method
            )
        })?;
        let Some(obj) = envelope.as_object() else {
            return Err(format!(
                "leaf `{}.{}` returned non-object JSON envelope",
                ctx.cap, ctx.method
            ));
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

        if let Some(ok_json) = obj.get("ok") {
            let target_ty = match &resolved_ret_ty {
                Some(Ty::Result(ok_ty, _)) => ok_ty.as_ref().clone(),
                Some(other) => other.clone(),
                None => Ty::Dynamic,
            };
            let decoded = json_value_to_rsc(ok_json, &target_ty, ctx.program).map_err(|e| {
                format!(
                    "failed to decode return value from `{}.{}`: {e}",
                    ctx.cap, ctx.method
                )
            })?;
            if is_result_method {
                Ok(Value::Result {
                    is_ok: true,
                    val: Box::new(decoded),
                })
            } else {
                Ok(decoded)
            }
        } else if let Some(err_json) = obj.get("err") {
            let msg = err_json
                .as_str()
                .map(str::to_string)
                .unwrap_or_else(|| err_json.to_string());
            if is_result_method {
                let err_val = match &resolved_ret_ty {
                    Some(Ty::Result(_, err_ty)) if matches!(err_ty.as_ref(), Ty::String) => {
                        Value::String(Arc::new(msg))
                    }
                    _ if ctx.program.structs.contains_key("Error") => {
                        Value::Struct(Arc::new(StructVal {
                            name: "Error".to_string(),
                            fields: vec![("message".to_string(), Value::String(Arc::new(msg)))],
                        }))
                    }
                    _ => Value::String(Arc::new(msg)),
                };
                Ok(Value::Result {
                    is_ok: false,
                    val: Box::new(err_val),
                })
            } else {
                Err(format!("{}.{}: {msg}", ctx.cap, ctx.method))
            }
        } else {
            Err(format!(
                "leaf `{}.{}` JSON envelope missing `ok` or `err` key",
                ctx.cap, ctx.method
            ))
        }
    }))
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

fn is_error_type_item(item: &Item) -> bool {
    match item {
        Item::Struct(s) => s.name == "Error",
        Item::Enum(e) => e.name == "Error",
        _ => false,
    }
}

fn parse_file(sm: &mut SourceMap, path: &Path) -> Result<(Module, Vec<Diagnostic>), String> {
    let (_, module, diagnostics) = parse_file_with_id(sm, path)?;
    Ok((module, diagnostics))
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

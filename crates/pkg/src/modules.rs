//! Modules: every folder of a package's source directory is a module with
//! its own functions and types.
//!
//! The files of one folder see each other. A function of another module is
//! called through the module (`use billing`, `billing::total()`), a type of
//! another module is imported by name (`use billing::{Invoice}`). Only `pub`
//! items leave their folder. The files directly in the source directory are
//! the root module; a dependency's root module is called by the package name.
//!
//! A native leaf is a package too. Its modules are its contract files:
//! `contract.rsx` is the root module, `contract/query.rsx` the module
//! `query`. A capability keeps its own name behind the parser, but a file
//! that uses the capability of a leaf imports it by name like a type.
//!
//! The type checker, the IR and the VM know one flat set of names. This pass
//! runs between parser and type checker: it gives every function and type of
//! a module an internal name (see [`MODULE_SEPARATOR`]), rewrites each use to
//! the internal name of what it refers to, and reports what the module rules
//! forbid. A name it cannot place stays as written, so the type checker
//! reports it; [`Resolution::explain`] then says where such a name lives.

mod explain;
mod imports;
mod names;

use std::collections::{BTreeMap, HashMap, HashSet};

use rsc_diagnostics::{Diagnostic, MODULE_SEPARATOR};
use rsc_leafs::{resolve_std_calls, std_exports};
use rsc_parser::ast::{Item, Module, UseDecl};
use rsc_parser::parse_source;
use rsc_typeck::{ExtensionScopes, FileExtensions};

use names::Resolver;

pub(crate) struct PackageInput {
    /// `package.name` of its `rsc.toml`.
    pub name: String,
    /// The project that is checked, as opposed to one of its dependencies.
    pub is_root: bool,
    /// A native leaf: its files are contracts.
    pub is_leaf: bool,
    /// The names under `[dependencies]`, each with the index of the package
    /// in the list given to [`resolve`].
    pub dependencies: HashMap<String, usize>,
    pub files: Vec<FileInput>,
}

pub(crate) struct FileInput {
    pub file_id: u32,
    /// The folders between the source directory and the file: empty for the
    /// root module, `["billing", "tax"]` for `src/billing/tax/rates.rsx`.
    /// For the contract of a leaf module, the path of the module.
    pub module_path: Vec<String>,
    /// How the folder of the file is shown in a message (`src/billing`); for
    /// a contract, the file itself (`contract/query.rsx`).
    pub folder: String,
    /// The contract declares the `Error` type that every leaf and the
    /// standard modules share, and whether it is `pub`. The type is known as
    /// `Error` everywhere and is not among the items of `ast`.
    pub shared_error: Option<bool>,
    pub ast: Module,
}

pub(crate) struct Resolution {
    /// The items of every package with internal names, in the order of the
    /// packages and files given.
    pub items: Vec<Vec<Item>>,
    pub diagnostics: Vec<Diagnostic>,
    project: Project,
    scopes: HashMap<u32, FileScope>,
    /// The modules whose extension methods each file can use.
    pub extension_scopes: ExtensionScopes,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Function,
    Const,
    Struct,
    Enum,
    Interface,
}

impl ItemKind {
    fn keyword(self) -> &'static str {
        match self {
            ItemKind::Function => "fn",
            ItemKind::Const => "const",
            ItemKind::Struct => "struct",
            ItemKind::Enum => "enum",
            ItemKind::Interface => "interface",
        }
    }
}

#[derive(Clone, Copy)]
struct Declaration {
    is_pub: bool,
    kind: ItemKind,
}

struct ModuleInfo {
    package: usize,
    path: Vec<String>,
    /// What precedes [`MODULE_SEPARATOR`] in the internal names of the
    /// module. Empty for the root module of the root package, whose names
    /// stay as written: `main`, `routes` and the tests are found by name.
    prefix: String,
    functions: HashMap<String, Declaration>,
    types: HashMap<String, Declaration>,
    /// What the files of the module declare under a name that is the same
    /// everywhere, each with whether it is `pub`: its capabilities, and the
    /// shared `Error` type of a leaf contract. They go into the braces of a
    /// `use` line like a type.
    shared: HashMap<String, bool>,
}

impl ModuleInfo {
    fn internal(&self, name: &str) -> String {
        if self.prefix.is_empty() {
            name.to_string()
        } else {
            format!("{}{MODULE_SEPARATOR}{name}", self.prefix)
        }
    }

    fn public_names(names: &HashMap<String, Declaration>) -> Vec<&str> {
        let mut public: Vec<&str> = names
            .iter()
            .filter(|(_, declaration)| declaration.is_pub)
            .map(|(name, _)| name.as_str())
            .collect();
        public.sort_unstable();
        public
    }

    /// What the braces of a `use` line of this module can hold: its public
    /// types, capabilities and shared `Error`.
    fn importable_names(&self) -> Vec<&str> {
        let mut names = Self::public_names(&self.types);
        names.extend(
            self.shared
                .iter()
                .filter(|(_, is_pub)| **is_pub)
                .map(|(name, _)| name.as_str()),
        );
        names.sort_unstable();
        names
    }

    fn has_capabilities(&self) -> bool {
        self.shared.keys().any(|name| name != SHARED_ERROR)
    }
}

/// The type that the standard modules and the leafs share under one name.
const SHARED_ERROR: &str = "Error";

struct PackageInfo {
    name: String,
    is_root: bool,
    is_leaf: bool,
    dependencies: HashMap<String, usize>,
    modules: BTreeMap<Vec<String>, usize>,
}

struct Project {
    packages: Vec<PackageInfo>,
    modules: Vec<ModuleInfo>,
    /// For every package, the modules a file of it can import, each with the
    /// way the file writes it, in the order of the `use` paths.
    importable: Vec<Vec<(ModuleName, usize)>>,
    /// The capabilities of every module with the module that declares each.
    /// A file that uses one of another module imports it by name.
    module_capabilities: HashMap<String, usize>,
    /// The public types and capabilities of the standard modules by name,
    /// each with the modules that declare it and whether it is a capability.
    standard_names: HashMap<String, (Vec<&'static str>, bool)>,
}

/// How a file of one package writes a module: `use billing/tax`, `tax::`.
struct ModuleName {
    use_path: String,
    qualifier: String,
}

#[derive(Default)]
struct FileScope {
    package: usize,
    module: usize,
    /// `tax` -> the module that `tax::rate()` calls into.
    qualifiers: HashMap<String, usize>,
    /// `http` -> `std/http`: the standard modules the file imports.
    standard_qualifiers: HashMap<String, String>,
    /// A type imported by name -> the module it comes from.
    imported_types: HashMap<String, usize>,
    /// The names in the braces of the `use` line of each imported module.
    imported_names: HashMap<usize, Vec<String>>,
    /// The capabilities imported by name.
    imported_capabilities: HashSet<String>,
    /// The types and capabilities of the standard modules imported by name.
    imported_standard: HashSet<String>,
    /// The names in the braces of each standard `use` line, by module.
    standard_symbols: HashMap<String, Vec<String>>,
}

/// Gives every function and type of a module its internal name and rewrites
/// the uses. `Err` is a mistake in the layout of the folders, which has no
/// place in a file to point at.
pub(crate) fn resolve(packages: Vec<PackageInput>) -> Result<Resolution, String> {
    let project = Project::build(&packages)?;
    let mut diagnostics = Vec::new();
    let mut scopes = HashMap::new();
    let mut extension_scopes = ExtensionScopes::default();
    let mut items = Vec::with_capacity(packages.len());

    for (package_index, package) in packages.into_iter().enumerate() {
        let mut package_items = Vec::new();
        for file in package.files {
            let module = project.packages[package_index].modules[&file.module_path];
            let scope = project.file_scope(package_index, module, &file.ast, &mut diagnostics);
            let mut ast = file.ast;
            // The standard modules come first: `http::json(...)` is a call
            // into `std/http`, unless the file imports a module of the
            // project under that name, or the project has one and the file
            // does not import `std/http`. A `Crypto` that the project or a
            // leaf declares is not the capability of `std/crypto` either.
            diagnostics.extend(resolve_std_calls(&mut ast, &|name| {
                let own = &project.modules[module];
                scope.qualifiers.contains_key(name)
                    || scope.imported_types.contains_key(name)
                    || scope.imported_capabilities.contains(name)
                    || own.types.contains_key(name)
                    || (name != SHARED_ERROR && own.shared.contains_key(name))
                    || project.module_capabilities.contains_key(name)
                    || (!scope.standard_qualifiers.contains_key(name)
                        && project
                            .module_called(package_index, name, Some(module))
                            .is_some())
            }));
            let own_label = project.module_label(module);
            let mut imported: std::collections::BTreeSet<String> = scope
                .qualifiers
                .values()
                .map(|&module| project.module_label(module))
                .collect();
            imported.extend(scope.standard_symbols.keys().cloned());
            extension_scopes.files.insert(
                file.file_id,
                FileExtensions {
                    own: own_label.clone(),
                    imported,
                },
            );
            for item in &mut ast.items {
                if let Item::Impl(decl) = item {
                    decl.module = own_label.clone();
                }
            }
            let mut resolver = Resolver::new(&project, &scope, &mut diagnostics);
            for item in &mut ast.items {
                resolver.item(item);
            }
            let unimported = resolver.unimported_standard;
            // What the type checker knows of a standard module comes from
            // the `use` lines, so the module of a name that is reported
            // stays known and nothing else is said about the name.
            for (module, name, span) in unimported {
                ast.items.push(Item::Use(UseDecl {
                    path: module.split('/').map(str::to_string).collect(),
                    symbols: vec![name],
                    span,
                }));
            }
            scopes.insert(file.file_id, scope);
            package_items.extend(ast.items);
        }
        items.push(package_items);
    }

    Ok(Resolution {
        items,
        diagnostics,
        project,
        scopes,
        extension_scopes,
    })
}

fn list_of(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|name| format!("`{name}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [only] => only.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// A module is called by a name of the language: a folder such as
/// `my-module` or `match` cannot be written in `use` or before `::`.
fn is_module_name(segment: &str) -> bool {
    let (module, diagnostics) = parse_source(0, &format!("use {segment}"));
    diagnostics.is_empty()
        && matches!(
            module.items.as_slice(),
            [Item::Use(import)] if import.path == [segment] && import.symbols.is_empty()
        )
}

impl Project {
    fn build(inputs: &[PackageInput]) -> Result<Self, String> {
        let mut packages = Vec::with_capacity(inputs.len());
        let mut modules: Vec<ModuleInfo> = Vec::new();

        for (package_index, input) in inputs.iter().enumerate() {
            let mut package_modules: BTreeMap<Vec<String>, usize> = BTreeMap::new();
            for file in &input.files {
                let module = match package_modules.get(&file.module_path) {
                    Some(&module) => module,
                    None => {
                        Self::check_folder(input, file)?;
                        let path = file.module_path.join("/");
                        let prefix = match (input.is_root, path.is_empty()) {
                            (true, _) => path,
                            (false, true) => package_index.to_string(),
                            (false, false) => format!("{package_index}/{path}"),
                        };
                        modules.push(ModuleInfo {
                            package: package_index,
                            path: file.module_path.clone(),
                            prefix,
                            functions: HashMap::new(),
                            types: HashMap::new(),
                            shared: HashMap::new(),
                        });
                        package_modules.insert(file.module_path.clone(), modules.len() - 1);
                        modules.len() - 1
                    }
                };
                if let Some(is_pub) = file.shared_error {
                    modules[module]
                        .shared
                        .entry(SHARED_ERROR.to_string())
                        .or_insert(is_pub);
                }
                for item in &file.ast.items {
                    let (names, name, is_pub, kind) = match item {
                        Item::Fn(f) => (
                            &mut modules[module].functions,
                            &f.sig.name,
                            f.sig.is_pub,
                            ItemKind::Function,
                        ),
                        Item::Const(c) => (
                            &mut modules[module].functions,
                            &c.name,
                            c.is_pub,
                            ItemKind::Const,
                        ),
                        Item::Struct(s) => (
                            &mut modules[module].types,
                            &s.name,
                            s.is_pub,
                            ItemKind::Struct,
                        ),
                        Item::Enum(e) => (
                            &mut modules[module].types,
                            &e.name,
                            e.is_pub,
                            ItemKind::Enum,
                        ),
                        Item::Interface(i) => (
                            &mut modules[module].types,
                            &i.name,
                            i.is_pub,
                            ItemKind::Interface,
                        ),
                        Item::Capability(c) => {
                            // An internal name is the native side of the
                            // plain functions of a leaf module, not a
                            // capability a program can name.
                            if !c.name.contains(MODULE_SEPARATOR) {
                                modules[module]
                                    .shared
                                    .entry(c.name.clone())
                                    .or_insert(c.is_pub);
                            }
                            continue;
                        }
                        Item::Use(_) | Item::Impl(_) | Item::FnSig(_) | Item::Test(_) => continue,
                    };
                    // A second definition is reported by the type checker;
                    // the first one stays the meaning of the name.
                    names
                        .entry(name.clone())
                        .or_insert(Declaration { is_pub, kind });
                }
            }
            packages.push(PackageInfo {
                name: input.name.clone(),
                is_root: input.is_root,
                is_leaf: input.is_leaf,
                dependencies: input.dependencies.clone(),
                modules: package_modules,
            });
        }

        let module_capabilities = modules
            .iter()
            .enumerate()
            .flat_map(|(index, module)| {
                module
                    .shared
                    .keys()
                    .filter(|name| *name != SHARED_ERROR)
                    .map(move |name| (name.clone(), index))
            })
            .collect();
        let mut standard_names: HashMap<String, (Vec<&'static str>, bool)> = HashMap::new();
        for (name, module, is_capability) in std_exports() {
            standard_names
                .entry(name)
                .or_insert_with(|| (Vec::new(), is_capability))
                .0
                .push(module);
        }
        let mut project = Self {
            packages,
            modules,
            importable: Vec::new(),
            module_capabilities,
            standard_names,
        };
        project.importable = (0..project.packages.len())
            .map(|package| {
                let mut found: Vec<(ModuleName, usize)> = (0..project.modules.len())
                    .filter_map(|module| Some((project.name_from(package, module)?, module)))
                    .collect();
                found.sort_by(|(left, _), (right, _)| left.use_path.cmp(&right.use_path));
                found
            })
            .collect();
        Ok(project)
    }

    /// How a module is written in a `use` line and in a message: the folder
    /// path in the project, the package name and the folder path in a
    /// dependency, empty for the root module of the project.
    fn module_label(&self, module: usize) -> String {
        let info = &self.modules[module];
        let package = &self.packages[info.package];
        let path = info.path.join("/");
        if package.is_root {
            path
        } else if path.is_empty() {
            package.name.clone()
        } else {
            format!("{}/{path}", package.name)
        }
    }

    fn check_folder(package: &PackageInput, file: &FileInput) -> Result<(), String> {
        let Some(first) = file.module_path.first() else {
            return Ok(());
        };
        let folder = &file.folder;
        let (what, holds) = if package.is_leaf {
            ("contract", "A contract file of a leaf")
        } else {
            ("folder", "A folder with `.rsx` files")
        };
        if let Some(segment) = file
            .module_path
            .iter()
            .find(|segment| !is_module_name(segment))
        {
            return Err(format!(
                "{what} `{folder}` cannot be a module: `{segment}` is not a name. {holds} is a module and is called by its name (`use {segment}`), so it is written like a function name: letters, digits and `_`, and not a keyword"
            ));
        }
        if first == "std" {
            return Err(format!(
                "{what} `{folder}` cannot be a module: `std` is the standard library (`use std/sql::{{Sql}}`). Give the {what} another name"
            ));
        }
        if package.dependencies.contains_key(first) {
            return Err(format!(
                "{what} `{folder}` and the package `{first}` under `[dependencies]` have the same name, so `use {first}` could mean either. Give the {what} or the dependency another name"
            ));
        }
        Ok(())
    }

    /// How a file of `from_package` writes `module`: `None` for the root
    /// module of its own package and for a module of a package it does not
    /// depend on.
    fn name_from(&self, from_package: usize, module: usize) -> Option<ModuleName> {
        let info = &self.modules[module];
        if info.package == from_package {
            let qualifier = info.path.last()?.clone();
            return Some(ModuleName {
                use_path: info.path.join("/"),
                qualifier,
            });
        }
        let mut names: Vec<&String> = self.packages[from_package]
            .dependencies
            .iter()
            .filter(|(_, dependency)| **dependency == info.package)
            .map(|(name, _)| name)
            .collect();
        names.sort();
        let name = names.first()?;
        Some(match info.path.last() {
            Some(last) => ModuleName {
                use_path: format!("{name}/{}", info.path.join("/")),
                qualifier: last.clone(),
            },
            None => ModuleName {
                use_path: (*name).clone(),
                qualifier: (*name).clone(),
            },
        })
    }

    /// The module that a file of `package` calls `qualifier`, other than
    /// `except`: the first in the order of the `use` paths.
    fn module_called(
        &self,
        package: usize,
        qualifier: &str,
        except: Option<usize>,
    ) -> Option<usize> {
        self.importable[package]
            .iter()
            .find(|(name, module)| name.qualifier == qualifier && Some(*module) != except)
            .map(|(_, module)| *module)
    }

    /// What a module of `module`'s package is on disk, for a message about
    /// what leaves it: a folder, or a contract of a native leaf.
    fn place_of(&self, module: usize) -> &'static str {
        if self.packages[self.modules[module].package].is_leaf {
            "contract"
        } else {
            "folder"
        }
    }

    fn root_module_of_root(&self) -> Option<usize> {
        let (_, package) = self
            .packages
            .iter()
            .enumerate()
            .find(|(_, package)| package.is_root)?;
        package.modules.get(&Vec::new()).copied()
    }

    /// The `use` line that imports `module` into a file with `scope`,
    /// keeping the names the file already imports from it and adding `name`.
    fn use_line(&self, scope: &FileScope, module: usize, name: Option<&str>) -> String {
        let use_path = self
            .name_from(scope.package, module)
            .map(|module_name| module_name.use_path)
            .unwrap_or_default();
        let mut names: Vec<&str> = scope
            .imported_names
            .get(&module)
            .map(|names| names.iter().map(String::as_str).collect())
            .unwrap_or_default();
        if let Some(name) = name
            && !names.contains(&name)
        {
            names.push(name);
        }
        if names.is_empty() {
            format!("use {use_path}")
        } else {
            format!("use {use_path}::{{{}}}", names.join(", "))
        }
    }

    fn own_modules_help(&self, package: usize) -> String {
        let modules: Vec<String> = self.packages[package]
            .modules
            .keys()
            .filter(|path| !path.is_empty())
            .map(|path| path.join("/"))
            .collect();
        let names: Vec<&str> = modules.iter().map(String::as_str).collect();
        if names.is_empty() {
            "there is none yet".to_string()
        } else {
            format!(
                "there {} {}",
                if names.len() == 1 { "is" } else { "are" },
                list_of(&names)
            )
        }
    }
}

const ROOT_MODULE_HELP: &str = "the files directly in the source folder are the entry of the package, and its folders cannot use them: move what is shared into a folder, for example `src/shared/`, and import that module with `use shared`";

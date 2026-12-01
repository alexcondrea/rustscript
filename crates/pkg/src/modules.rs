//! Modules: every folder of a package's source directory is a module with
//! its own functions and types.
//!
//! The files of one folder see each other. A function of another module is
//! called through the module (`use billing`, `billing::total()`), a type of
//! another module is imported by name (`use billing::{Invoice}`). Only `pub`
//! items leave their folder. The files directly in the source directory are
//! the root module; a dependency's root module is called by the package name.
//!
//! The type checker, the IR and the VM know one flat set of names. This pass
//! runs between parser and type checker: it gives every function and type of
//! a module an internal name (see [`MODULE_SEPARATOR`]), rewrites each use to
//! the internal name of what it refers to, and reports what the module rules
//! forbid. A name it cannot place stays as written, so the type checker
//! reports it; [`Resolution::explain`] then says where such a name lives.

use std::collections::{BTreeMap, HashMap, HashSet};

use rsc_diagnostics::{Diagnostic, MODULE_SEPARATOR, Span};
use rsc_leafs::{Export, check_imports, check_package_imports};
use rsc_parser::ast::{
    Block, CallArg, Expr, FieldDecl, FnDecl, FnSig, HtmlChild, HtmlElement, InterpPart, Item,
    Module, Param, Pattern, Stmt, TypeExpr, UseDecl, VariantKind, VariantPatternKind,
};
use rsc_parser::{not_an_import_message, parse_source};

/// What a name under `[dependencies]` stands for.
pub(crate) enum Dependency {
    /// A `.rsx` package: its index in the list given to [`resolve`].
    Pure(usize),
    /// A native leaf with what its contract declares. Its items are not part
    /// of any module: a capability is known under its own name everywhere.
    Leaf(Vec<Export>),
}

pub(crate) struct PackageInput {
    /// `package.name` of its `rsc.toml`.
    pub name: String,
    /// The project that is checked, as opposed to one of its dependencies.
    pub is_root: bool,
    pub dependencies: HashMap<String, Dependency>,
    pub files: Vec<FileInput>,
}

pub(crate) struct FileInput {
    pub file_id: u32,
    /// The folders between the source directory and the file: empty for the
    /// root module, `["billing", "tax"]` for `src/billing/tax/rates.rsx`.
    pub module_path: Vec<String>,
    /// How the folder of the file is shown in a message (`src/billing`).
    pub folder: String,
    pub ast: Module,
}

pub(crate) struct Resolution {
    /// The items of every package with internal names, in the order of the
    /// packages and files given.
    pub items: Vec<Vec<Item>>,
    pub diagnostics: Vec<Diagnostic>,
    project: Project,
    scopes: HashMap<u32, FileScope>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ItemKind {
    Function,
    Struct,
    Enum,
    Interface,
}

impl ItemKind {
    fn keyword(self) -> &'static str {
        match self {
            ItemKind::Function => "fn",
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
}

struct PackageInfo {
    name: String,
    is_root: bool,
    dependencies: HashMap<String, Dependency>,
    modules: BTreeMap<Vec<String>, usize>,
}

struct Project {
    packages: Vec<PackageInfo>,
    modules: Vec<ModuleInfo>,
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
    /// A type imported by name -> the module it comes from.
    imported_types: HashMap<String, usize>,
    /// The names in the braces of the `use` line of each imported module.
    imported_names: HashMap<usize, Vec<String>>,
}

/// Gives every function and type of a module its internal name and rewrites
/// the uses. `Err` is a mistake in the layout of the folders, which has no
/// place in a file to point at.
pub(crate) fn resolve(packages: Vec<PackageInput>) -> Result<Resolution, String> {
    let project = Project::build(&packages)?;
    let mut diagnostics = Vec::new();
    let mut scopes = HashMap::new();
    let mut items = Vec::with_capacity(packages.len());

    for (package_index, package) in packages.into_iter().enumerate() {
        let mut package_items = Vec::new();
        for file in package.files {
            let module = project.packages[package_index].modules[&file.module_path];
            let scope = project.file_scope(package_index, module, &file.ast, &mut diagnostics);
            let mut resolver = Resolver {
                project: &project,
                scope: &scope,
                locals: Vec::new(),
                type_params: Vec::new(),
                reported_root_names: HashSet::new(),
                diagnostics: &mut diagnostics,
            };
            let mut ast = file.ast;
            for item in &mut ast.items {
                resolver.item(item);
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
                        });
                        package_modules.insert(file.module_path.clone(), modules.len() - 1);
                        modules.len() - 1
                    }
                };
                for item in &file.ast.items {
                    let (names, name, is_pub, kind) = match item {
                        Item::Fn(f) => (
                            &mut modules[module].functions,
                            &f.sig.name,
                            f.sig.is_pub,
                            ItemKind::Function,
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
                        Item::Use(_) | Item::Impl(_) | Item::Capability(_) | Item::Test(_) => {
                            continue;
                        }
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
                dependencies: HashMap::new(),
                modules: package_modules,
            });
        }

        let mut project = Self { packages, modules };
        for (package, input) in project.packages.iter_mut().zip(inputs) {
            for (name, dependency) in &input.dependencies {
                let dependency = match dependency {
                    Dependency::Pure(index) => Dependency::Pure(*index),
                    Dependency::Leaf(exports) => Dependency::Leaf(exports.clone()),
                };
                package.dependencies.insert(name.clone(), dependency);
            }
        }
        Ok(project)
    }

    fn check_folder(package: &PackageInput, file: &FileInput) -> Result<(), String> {
        let Some(first) = file.module_path.first() else {
            return Ok(());
        };
        let folder = &file.folder;
        if let Some(segment) = file
            .module_path
            .iter()
            .find(|segment| !is_module_name(segment))
        {
            return Err(format!(
                "folder `{folder}` cannot be a module: `{segment}` is not a name. A folder with `.rsx` files is a module and is called by its name (`use {segment}`), so it is written like a function name: letters, digits and `_`, and not a keyword"
            ));
        }
        if first == "std" {
            return Err(format!(
                "folder `{folder}` cannot be a module: `std` is the standard library (`use std/sql::{{Sql}}`). Give the folder another name"
            ));
        }
        if package.dependencies.contains_key(first) {
            return Err(format!(
                "folder `{folder}` and the package `{first}` under `[dependencies]` have the same name, so `use {first}` could mean either. Give the folder or the dependency another name"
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
            .filter(|(_, dependency)| {
                matches!(dependency, Dependency::Pure(index) if *index == info.package)
            })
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

    /// Every module a file of `package` can import, in a stable order.
    fn importable_from(&self, package: usize) -> Vec<usize> {
        let mut found: Vec<(String, usize)> = (0..self.modules.len())
            .filter_map(|module| Some((self.name_from(package, module)?.use_path, module)))
            .collect();
        found.sort();
        found.into_iter().map(|(_, module)| module).collect()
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

    fn file_scope(
        &self,
        package: usize,
        module: usize,
        ast: &Module,
        diagnostics: &mut Vec<Diagnostic>,
    ) -> FileScope {
        let mut scope = FileScope {
            package,
            module,
            ..FileScope::default()
        };
        for item in &ast.items {
            if let Item::Use(import) = item {
                self.import(&mut scope, import, diagnostics);
            }
        }
        scope
    }

    fn import(&self, scope: &mut FileScope, import: &UseDecl, diagnostics: &mut Vec<Diagnostic>) {
        let package = &self.packages[scope.package];
        let Some(first) = import.path.first() else {
            return;
        };
        let line = Module {
            items: vec![Item::Use(import.clone())],
            span: import.span,
        };
        let written = import.path.join("/");

        if first == "std" {
            diagnostics.extend(check_imports(&line, &[]));
            return;
        }

        let target = match package.dependencies.get(first) {
            Some(Dependency::Leaf(exports)) => {
                if import.path.len() == 1 {
                    let leafs = HashMap::from([(first.clone(), exports.clone())]);
                    diagnostics.extend(check_package_imports(&line, &leafs));
                } else {
                    diagnostics.push(
                        Diagnostic::error(
                            "imports",
                            format!("package `{first}` has no modules"),
                            import.span,
                        )
                        .with_help(format!(
                            "`{first}` is a native leaf: its capability and types are imported by name, as in `use {first}::{{...}}`"
                        )),
                    );
                }
                return;
            }
            Some(Dependency::Pure(dependency)) => {
                let dependency = &self.packages[*dependency];
                match dependency.modules.get(&import.path[1..]) {
                    Some(&module) => module,
                    None => {
                        diagnostics.push(self.missing_package_module(first, dependency, import));
                        return;
                    }
                }
            }
            None => match package.modules.get(&import.path) {
                Some(&module) if !import.path.is_empty() => module,
                _ => {
                    diagnostics.push(self.missing_own_module(scope.package, import, &line));
                    return;
                }
            },
        };

        if target == scope.module {
            diagnostics.push(
                Diagnostic::error(
                    "imports",
                    format!("`{written}` is the module of this file"),
                    import.span,
                )
                .with_help(
                    "the files of one folder see each other without `use`: remove this line and write the names without the module in front",
                ),
            );
            return;
        }

        if let Some(symbol) = import
            .symbols
            .iter()
            .find(|symbol| self.is_submodule(target, symbol))
        {
            diagnostics.push(submodule_error(&written, symbol, import.span));
            return;
        }

        let qualifier = import.path.last().unwrap_or(first).clone();
        match scope.qualifiers.get(&qualifier) {
            Some(&earlier) if earlier == target => {
                let mut names: Vec<&str> = scope
                    .imported_names
                    .get(&target)
                    .map(|names| names.iter().map(String::as_str).collect())
                    .unwrap_or_default();
                for symbol in &import.symbols {
                    if !names.contains(&symbol.as_str()) {
                        names.push(symbol);
                    }
                }
                let merged = if names.is_empty() {
                    format!("use {written}")
                } else {
                    format!("use {written}::{{{}}}", names.join(", "))
                };
                diagnostics.push(
                    Diagnostic::error(
                        "imports",
                        format!("module `{written}` is imported twice in this file"),
                        import.span,
                    )
                    .with_help(format!(
                        "a module has one `use` line per file: merge the two into `{merged}`"
                    )),
                );
                return;
            }
            Some(&earlier) => {
                let earlier = self
                    .name_from(scope.package, earlier)
                    .map(|name| name.use_path)
                    .unwrap_or_default();
                diagnostics.push(
                    Diagnostic::error(
                        "imports",
                        format!(
                            "`{qualifier}` names two modules in this file: `{earlier}` and `{written}`"
                        ),
                        import.span,
                    )
                    .with_help(format!(
                        "a module is called by the last part of its path (`{qualifier}::name(...)`), so two modules with the same folder name cannot be used in one file: rename one of the folders"
                    )),
                );
                return;
            }
            None => {
                scope.qualifiers.insert(qualifier.clone(), target);
            }
        }

        let info = &self.modules[target];
        let public_types = ModuleInfo::public_names(&info.types);
        let importable: Vec<&str> = import
            .symbols
            .iter()
            .map(String::as_str)
            .filter(|symbol| public_types.contains(symbol))
            .collect();
        let use_line_without = |skipped: &str| {
            let kept: Vec<&str> = importable
                .iter()
                .copied()
                .filter(|name| *name != skipped)
                .collect();
            if kept.is_empty() {
                format!("use {written}")
            } else {
                format!("use {written}::{{{}}}", kept.join(", "))
            }
        };

        for symbol in &import.symbols {
            if let Some(declaration) = info.types.get(symbol) {
                if !declaration.is_pub {
                    diagnostics.push(
                        Diagnostic::error(
                            "imports",
                            format!("`{symbol}` is private to module `{written}`"),
                            import.span,
                        )
                        .with_help(format!(
                            "only `pub` items are visible outside their folder: declare it `pub {} {symbol}` in `{written}`",
                            declaration.kind.keyword()
                        )),
                    );
                    continue;
                }
                if self.modules[scope.module].types.contains_key(symbol) {
                    diagnostics.push(
                        Diagnostic::error(
                            "imports",
                            format!(
                                "`{symbol}` is imported from `{written}` and also defined in this module"
                            ),
                            import.span,
                        )
                        .with_help(
                            "two types with one name cannot be used in one file: give one of them another name",
                        ),
                    );
                    continue;
                }
                if let Some(&other) = scope.imported_types.get(symbol)
                    && other != target
                {
                    let other = self
                        .name_from(scope.package, other)
                        .map(|name| name.use_path)
                        .unwrap_or_default();
                    diagnostics.push(
                        Diagnostic::error(
                            "imports",
                            format!("`{symbol}` is imported from both `{other}` and `{written}`"),
                            import.span,
                        )
                        .with_help(
                            "two types with one name cannot be used in one file: give one of them another name",
                        ),
                    );
                    continue;
                }
                scope.imported_types.insert(symbol.clone(), target);
                scope
                    .imported_names
                    .entry(target)
                    .or_default()
                    .push(symbol.clone());
            } else if info.functions.contains_key(symbol) {
                diagnostics.push(
                    Diagnostic::error(
                        "imports",
                        format!("`{symbol}` is a function: a function is not imported by name"),
                        import.span,
                    )
                    .with_help(format!(
                        "call it through its module: `{}` and then `{qualifier}::{symbol}(...)`; the braces of a `use` line hold types only",
                        use_line_without(symbol)
                    )),
                );
            } else {
                let help = if public_types.is_empty() {
                    format!(
                        "`{written}` has no public types; its functions are called as `{qualifier}::name(...)` after `use {written}`"
                    )
                } else {
                    format!(
                        "`{written}` has {}: `use {written}::{{{}}}`",
                        list_of(&public_types),
                        public_types.join(", ")
                    )
                };
                diagnostics.push(
                    Diagnostic::error(
                        "imports",
                        format!("module `{written}` has no type `{symbol}`"),
                        import.span,
                    )
                    .with_help(help),
                );
            }
        }
    }

    fn is_submodule(&self, module: usize, name: &str) -> bool {
        let info = &self.modules[module];
        let mut path = info.path.clone();
        path.push(name.to_string());
        self.packages[info.package].modules.contains_key(&path)
    }

    fn missing_package_module(
        &self,
        name: &str,
        dependency: &PackageInfo,
        import: &UseDecl,
    ) -> Diagnostic {
        let modules: Vec<String> = dependency
            .modules
            .keys()
            .filter(|path| !path.is_empty())
            .map(|path| path.join("/"))
            .collect();
        let module_names: Vec<&str> = modules.iter().map(String::as_str).collect();
        let wanted = import.path[1..].join("/");

        if wanted.is_empty() {
            let first = modules.first().cloned().unwrap_or_default();
            return Diagnostic::error(
                "imports",
                format!("package `{name}` has no code directly in its source folder"),
                import.span,
            )
            .with_help(format!(
                "its code is in the {} {}: `use {name}/{first}`",
                if modules.len() == 1 {
                    "module"
                } else {
                    "modules"
                },
                list_of(&module_names)
            ));
        }
        let help = match module_names.as_slice() {
            [] => format!(
                "`{name}` has no modules: `use {name}` imports the code directly in its source folder"
            ),
            [first, ..] => format!(
                "`{name}` has the {} {}: `use {name}/{first}`",
                if modules.len() == 1 {
                    "module"
                } else {
                    "modules"
                },
                list_of(&module_names)
            ),
        };
        Diagnostic::error(
            "imports",
            format!("package `{name}` has no module `{wanted}`"),
            import.span,
        )
        .with_help(help)
    }

    fn missing_own_module(&self, package: usize, import: &UseDecl, line: &Module) -> Diagnostic {
        let info = &self.packages[package];
        let written = import.path.join("/");

        if let [symbol] = import.symbols.as_slice() {
            let mut path = import.path.clone();
            path.push(symbol.clone());
            if info.modules.contains_key(&path) {
                return submodule_error(&written, symbol, import.span);
            }
        }

        let names_root = matches!(
            import.path.as_slice(),
            [only] if only == &info.name || matches!(only.as_str(), "crate" | "self" | "super" | "src" | "main")
        );
        if names_root {
            return Diagnostic::error("imports", "the root module cannot be imported", import.span)
                .with_help(ROOT_MODULE_HELP);
        }

        let is_built_in = not_an_import_message(import.symbols.last().map(String::as_str))
            != not_an_import_message(None);
        if is_built_in && let Some(diagnostic) = check_imports(line, &[]).into_iter().next() {
            return diagnostic;
        }

        let whose = if info.is_root {
            "this project"
        } else {
            "this package"
        };
        Diagnostic::error(
            "imports",
            format!(
                "`{written}` is neither a module of {whose}, a package it declares nor a standard module"
            ),
            import.span,
        )
        .with_help(format!(
            "a module is a folder with `.rsx` files in the source folder ({}); a package is imported by the name it has under `[dependencies]` in `rsc.toml`; built-in types and functions need no import",
            self.own_modules_help(package)
        ))
    }
}

/// `use billing::tax` for the module in the folder `billing/tax`.
fn submodule_error(written: &str, symbol: &str, span: Span) -> Diagnostic {
    Diagnostic::error(
        "imports",
        format!("`{symbol}` is a module inside `{written}`, not an item of it"),
        span,
    )
    .with_help(format!(
        "a module path is written with `/`: `use {written}/{symbol}`, then `{symbol}::name(...)`"
    ))
}

const ROOT_MODULE_HELP: &str = "the files directly in the source folder are the entry of the package, and its folders cannot use them: move what is shared into a folder, for example `src/shared/`, and import that module with `use shared`";

struct Resolver<'a> {
    project: &'a Project,
    scope: &'a FileScope,
    locals: Vec<HashSet<String>>,
    type_params: Vec<String>,
    /// A name of the root module is reported once per file.
    reported_root_names: HashSet<String>,
    diagnostics: &'a mut Vec<Diagnostic>,
}

/// What a module-qualified name such as `billing::total` refers to.
enum Qualified {
    Function(String),
    Type(String),
}

impl Resolver<'_> {
    fn own(&self) -> &ModuleInfo {
        &self.project.modules[self.scope.module]
    }

    fn is_local(&self, name: &str) -> bool {
        self.locals.iter().any(|scope| scope.contains(name))
    }

    fn bind(&mut self, name: &str) {
        if let Some(scope) = self.locals.last_mut() {
            scope.insert(name.to_string());
        }
    }

    fn bind_pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::Wildcard(_) | Pattern::Literal(_) => {}
            Pattern::Ident(name, _) => self.bind(name),
            Pattern::Tuple(parts, _)
            | Pattern::List {
                elements: parts, ..
            } => {
                for part in parts {
                    self.bind_pattern(part);
                }
            }
            Pattern::Variant { kind, .. } => match kind {
                VariantPatternKind::Unit => {}
                VariantPatternKind::Tuple(parts) => {
                    for part in parts {
                        self.bind_pattern(part);
                    }
                }
                VariantPatternKind::Struct { fields, .. } => {
                    for field in fields {
                        match &field.pattern {
                            Some(part) => self.bind_pattern(part),
                            None => self.bind(&field.name),
                        }
                    }
                }
            },
        }
    }

    /// The internal name of the type that `name` means in this file: a type
    /// of the module or one imported by name. `None` for everything else (a
    /// type parameter, a built-in or standard type, an unknown name).
    fn type_in_scope(&self, name: &str) -> Option<String> {
        if self.type_params.iter().any(|param| param == name) {
            return None;
        }
        if self.own().types.contains_key(name) {
            return Some(self.own().internal(name));
        }
        let module = self.scope.imported_types.get(name)?;
        Some(self.project.modules[*module].internal(name))
    }

    /// A module that the file can name with `qualifier` but has not imported.
    fn unimported_module(&self, qualifier: &str) -> Option<usize> {
        self.project
            .importable_from(self.scope.package)
            .into_iter()
            .filter(|module| *module != self.scope.module)
            .find(|module| {
                self.project
                    .name_from(self.scope.package, *module)
                    .is_some_and(|name| name.qualifier == qualifier)
            })
    }

    /// A name that this file cannot use because only a root module has it:
    /// the root module of its own package, seen from a folder, or the one of
    /// the project, seen from a package. Reports it once per file and
    /// answers with the internal name, so nothing else is reported for it.
    fn root_name(&mut self, name: &str, is_type: bool, span: Span) -> Option<String> {
        if name == "Error" || self.type_params.iter().any(|param| param == name) {
            return None;
        }
        let own_root = self.project.packages[self.scope.package]
            .modules
            .get(&Vec::new())
            .copied();
        let roots = [own_root, self.project.root_module_of_root()];
        let root = roots.into_iter().flatten().find(|root| {
            let root = &self.project.modules[*root];
            root.types.contains_key(name) || (!is_type && root.functions.contains_key(name))
        })?;
        if root == self.scope.module {
            return None;
        }
        let root = &self.project.modules[root];
        if self.reported_root_names.insert(name.to_string()) {
            let diagnostic = if root.package == self.scope.package {
                Diagnostic::error(
                    "modules",
                    format!("`{name}` is defined in the root module, which folders cannot use"),
                    span,
                )
                .with_help(ROOT_MODULE_HELP)
            } else {
                Diagnostic::error(
                    "modules",
                    format!(
                        "`{name}` is not defined in package `{}`",
                        self.project.packages[self.scope.package].name
                    ),
                    span,
                )
                .with_help(
                    "the project that uses the package defines it, and a package cannot use the code of a project that depends on it",
                )
            };
            self.diagnostics.push(diagnostic);
        }
        Some(root.internal(name))
    }

    fn type_name(&mut self, name: &mut String, span: Span) {
        if let Some((qualifier, rest)) = name.split_once("::") {
            let segments = [qualifier.to_string(), rest.to_string()];
            if !rest.contains("::")
                && let Some(Qualified::Type(internal)) = self.qualified(&segments, span, true)
            {
                *name = internal;
            }
            return;
        }
        match self.type_in_scope(name) {
            Some(internal) => *name = internal,
            None => {
                if let Some(internal) = self.root_name(name, true, span) {
                    *name = internal;
                }
            }
        }
    }

    fn type_expr(&mut self, ty: &mut TypeExpr) {
        match ty {
            TypeExpr::Unit(_) => {}
            TypeExpr::Named { name, args, span } => {
                self.type_name(name, *span);
                for arg in args {
                    self.type_expr(arg);
                }
            }
            TypeExpr::Optional(inner, _) => self.type_expr(inner),
            TypeExpr::Tuple(parts, _) => {
                for part in parts {
                    self.type_expr(part);
                }
            }
            TypeExpr::Fn { params, ret, .. } => {
                for param in params {
                    self.type_expr(param);
                }
                self.type_expr(ret);
            }
        }
    }

    /// `segments` when its first part names a module: `billing::total`,
    /// `billing::Invoice`. Reports what the module rules forbid and still
    /// answers with what was meant, so that nothing else is reported for the
    /// same mistake. `None` when the first part is no module, or the module
    /// has no such item (the type checker then reports the unknown path).
    fn qualified(&mut self, segments: &[String], span: Span, as_type: bool) -> Option<Qualified> {
        let [qualifier, name] = segments else {
            return None;
        };
        let written = segments.join("::");

        let (module, imported) = match self.scope.qualifiers.get(qualifier) {
            Some(&module) => (module, true),
            None => {
                if self.type_in_scope(qualifier).is_some() {
                    return None;
                }
                let own_name = self
                    .project
                    .name_from(self.scope.package, self.scope.module)
                    .map(|name| name.qualifier);
                if own_name.as_deref() == Some(qualifier.as_str()) || self.is_own_package(qualifier)
                {
                    return self.own_qualified(name, &written, span, as_type);
                }
                (self.unimported_module(qualifier)?, false)
            }
        };
        let info = &self.project.modules[module];
        let use_path = self
            .project
            .name_from(self.scope.package, module)
            .map(|name| name.use_path)
            .unwrap_or_default();

        if let Some(declaration) = info.types.get(name) {
            let internal = info.internal(name);
            let help = if declaration.is_pub {
                format!(
                    "write `{name}` and import it with `{}`",
                    self.project.use_line(self.scope, module, Some(name))
                )
            } else {
                format!(
                    "`{name}` is also private to `{use_path}`: declare it `pub {} {name}` there, then import it with `{}` and write `{name}`",
                    declaration.kind.keyword(),
                    self.project.use_line(self.scope, module, Some(name))
                )
            };
            self.diagnostics.push(
                Diagnostic::error(
                    "modules",
                    format!("`{written}` is a type: a type is imported by name"),
                    span,
                )
                .with_help(help),
            );
            return Some(Qualified::Type(internal));
        }

        let declaration = info.functions.get(name)?;
        if as_type {
            return None;
        }
        let internal = info.internal(name);
        if !imported {
            self.diagnostics.push(
                Diagnostic::error(
                    "modules",
                    format!("module `{use_path}` is not imported in this file"),
                    span,
                )
                .with_help(format!(
                    "add `{}` at the top of the file; `{written}(...)` then calls the function",
                    self.project.use_line(self.scope, module, None)
                )),
            );
        } else if !declaration.is_pub {
            self.diagnostics.push(
                Diagnostic::error(
                    "modules",
                    format!("function `{name}` is private to module `{use_path}`"),
                    span,
                )
                .with_help(format!(
                    "only `pub` functions can be called from another folder: declare it `pub fn {name}` in `{use_path}`"
                )),
            );
        }
        Some(Qualified::Function(internal))
    }

    fn is_own_package(&self, qualifier: &str) -> bool {
        let package = &self.project.packages[self.scope.package];
        self.own().path.is_empty() && !package.is_root && package.name == qualifier
    }

    /// `billing::total` written inside `billing`.
    fn own_qualified(
        &mut self,
        name: &str,
        written: &str,
        span: Span,
        as_type: bool,
    ) -> Option<Qualified> {
        let own = self.own();
        let found = if own.types.contains_key(name) {
            Qualified::Type(own.internal(name))
        } else if own.functions.contains_key(name) && !as_type {
            Qualified::Function(own.internal(name))
        } else {
            return None;
        };
        let (what, plain) = match found {
            Qualified::Type(_) => ("a type", format!("`{name}`")),
            Qualified::Function(_) => ("a function", format!("`{name}(...)`")),
        };
        self.diagnostics.push(
            Diagnostic::error(
                "modules",
                format!("`{written}` is {what} of this module"),
                span,
            )
            .with_help(format!(
                "write {plain}: the files of one folder see each other without the module in front"
            )),
        );
        Some(found)
    }

    /// `billing.total` where `billing` is a module and not a value: what the
    /// author meant, after reporting that a module is entered with `::`.
    fn module_with_dot(&mut self, base: &Expr, member: &str, is_call: bool) -> Option<String> {
        let Expr::Ident(qualifier, span) = base else {
            return None;
        };
        if self.is_local(qualifier)
            || self.own().functions.contains_key(qualifier)
            || self.type_in_scope(qualifier).is_some()
        {
            return None;
        }
        let (module, imported) = match self.scope.qualifiers.get(qualifier) {
            Some(&module) => (module, true),
            None => (self.unimported_module(qualifier)?, false),
        };
        let info = &self.project.modules[module];
        info.functions.get(member)?;
        let internal = info.internal(member);
        let call = if is_call {
            format!("`{qualifier}::{member}(...)`")
        } else {
            format!("`{qualifier}::{member}`")
        };
        let help = if imported {
            format!("write {call}")
        } else {
            format!(
                "add `{}` at the top of the file and write {call}",
                self.project.use_line(self.scope, module, None)
            )
        };
        self.diagnostics.push(
            Diagnostic::error(
                "modules",
                format!("`{qualifier}` is a module: its functions are called with `::`"),
                *span,
            )
            .with_help(help),
        );
        Some(internal)
    }

    /// The first part of `Shape::Circle` or the name in `Invoice { ... }`.
    fn type_path(&mut self, path: &mut Vec<String>, span: Span) {
        match path.len() {
            1 => {
                if let Some(internal) = self.type_in_scope(&path[0]) {
                    path[0] = internal;
                }
            }
            2 => {
                if let Some(Qualified::Type(internal)) = self.qualified(path, span, true) {
                    *path = vec![internal];
                } else if let Some(internal) = self.type_in_scope(&path[0]) {
                    path[0] = internal;
                } else {
                    let first = path[0].clone();
                    if let Some(internal) = self.root_name(&first, true, span) {
                        path[0] = internal;
                    }
                }
            }
            _ => {
                if let Some(Qualified::Type(internal)) = self.qualified(&path[..2], span, true) {
                    path.splice(..2, [internal]);
                } else if let Some(internal) = self.type_in_scope(&path[0]) {
                    path[0] = internal;
                }
            }
        }
    }

    fn pattern(&mut self, pattern: &mut Pattern) {
        match pattern {
            Pattern::Wildcard(_) | Pattern::Ident(_, _) => {}
            Pattern::Literal(literal) => self.expr(literal),
            Pattern::Tuple(parts, _)
            | Pattern::List {
                elements: parts, ..
            } => {
                for part in parts {
                    self.pattern(part);
                }
            }
            Pattern::Variant { path, kind, span } => {
                self.type_path(path, *span);
                match kind {
                    VariantPatternKind::Unit => {}
                    VariantPatternKind::Tuple(parts) => {
                        for part in parts {
                            self.pattern(part);
                        }
                    }
                    VariantPatternKind::Struct { fields, .. } => {
                        for field in fields {
                            if let Some(part) = &mut field.pattern {
                                self.pattern(part);
                            }
                        }
                    }
                }
            }
        }
    }

    fn block(&mut self, block: &mut Block) {
        self.locals.push(HashSet::new());
        for stmt in &mut block.stmts {
            match stmt {
                Stmt::Let {
                    pattern,
                    ty,
                    value,
                    else_block,
                    ..
                } => {
                    if let Some(ty) = ty {
                        self.type_expr(ty);
                    }
                    self.expr(value);
                    if let Some(else_block) = else_block {
                        self.block(else_block);
                    }
                    self.pattern(pattern);
                    self.bind_pattern(pattern);
                }
                Stmt::Var {
                    name, ty, value, ..
                } => {
                    if let Some(ty) = ty {
                        self.type_expr(ty);
                    }
                    self.expr(value);
                    self.bind(name);
                }
                Stmt::Assign { target, value, .. } => {
                    self.expr(target);
                    self.expr(value);
                }
                Stmt::Expr(expr) => self.expr(expr),
            }
        }
        if let Some(tail) = &mut block.tail {
            self.expr(tail);
        }
        self.locals.pop();
    }

    fn args(&mut self, type_args: &mut [TypeExpr], args: &mut [CallArg]) {
        for type_arg in type_args {
            self.type_expr(type_arg);
        }
        for arg in args {
            self.expr(&mut arg.value);
        }
    }

    fn html(&mut self, element: &mut HtmlElement) {
        for attr in &mut element.attrs {
            self.expr(&mut attr.value);
        }
        for child in &mut element.children {
            match child {
                HtmlChild::Text(_, _) => {}
                HtmlChild::Element(inner) => self.html(inner),
                HtmlChild::Expr(expr) => self.expr(expr),
            }
        }
    }

    fn expr(&mut self, expr: &mut Expr) {
        let replacement = match expr {
            Expr::Unit(_)
            | Expr::Int(_, _)
            | Expr::Float(_, _)
            | Expr::Decimal(_, _)
            | Expr::Bool(_, _)
            | Expr::String(_, _)
            | Expr::SelfVal(_)
            | Expr::Break(_)
            | Expr::Continue(_) => None,
            Expr::Interpolated(parts, _) => {
                for part in parts {
                    if let InterpPart::Expr(inner) = part {
                        self.expr(inner);
                    }
                }
                None
            }
            Expr::Ident(name, span) => {
                if !self.is_local(name) {
                    if self.own().functions.contains_key(name.as_str()) {
                        *name = self.own().internal(name);
                    } else if let Some(internal) = self.type_in_scope(name) {
                        *name = internal;
                    } else {
                        let (written, span) = (name.clone(), *span);
                        if let Some(internal) = self.root_name(&written, false, span) {
                            *name = internal;
                        }
                    }
                }
                None
            }
            Expr::Path(segments, span) => {
                let span = *span;
                match segments.len() {
                    2 => match self.qualified(segments, span, false) {
                        Some(Qualified::Function(internal)) | Some(Qualified::Type(internal)) => {
                            Some(Expr::Ident(internal, span))
                        }
                        None => {
                            if let Some(internal) = self.type_in_scope(&segments[0]) {
                                segments[0] = internal;
                            } else {
                                let first = segments[0].clone();
                                if let Some(internal) = self.root_name(&first, true, span) {
                                    segments[0] = internal;
                                }
                            }
                            None
                        }
                    },
                    _ => {
                        self.type_path(segments, span);
                        None
                    }
                }
            }
            Expr::Tuple(parts, _) | Expr::List(parts, _) => {
                for part in parts {
                    self.expr(part);
                }
                None
            }
            Expr::Map(entries, _) => {
                for (key, value) in entries {
                    self.expr(key);
                    self.expr(value);
                }
                None
            }
            Expr::StructLit {
                path,
                type_args,
                spread,
                fields,
                span,
            } => {
                self.type_path(path, *span);
                for type_arg in type_args {
                    self.type_expr(type_arg);
                }
                if let Some(spread) = spread {
                    self.expr(spread);
                }
                for field in fields {
                    self.expr(&mut field.value);
                }
                None
            }
            Expr::Unary { expr: inner, .. } | Expr::Try(inner, _) => {
                self.expr(inner);
                None
            }
            Expr::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
                None
            }
            Expr::Range { start, end, .. } => {
                self.expr(start);
                self.expr(end);
                None
            }
            Expr::Field {
                base, field, span, ..
            } => match self.module_with_dot(base, field, false) {
                Some(internal) => Some(Expr::Ident(internal, *span)),
                None => {
                    self.expr(base);
                    None
                }
            },
            Expr::Index { base, index, .. } => {
                self.expr(base);
                self.expr(index);
                None
            }
            Expr::Call {
                callee,
                type_args,
                args,
                ..
            } => {
                self.expr(callee);
                self.args(type_args, args);
                None
            }
            Expr::MethodCall {
                receiver,
                method,
                type_args,
                args,
                span,
                ..
            } => {
                self.args(type_args, args);
                match self.module_with_dot(receiver, method, true) {
                    Some(internal) => Some(Expr::Call {
                        callee: Box::new(Expr::Ident(internal, receiver.span())),
                        type_args: std::mem::take(type_args),
                        args: std::mem::take(args),
                        span: *span,
                    }),
                    None => {
                        self.expr(receiver);
                        None
                    }
                }
            }
            Expr::Block(block) => {
                self.block(block);
                None
            }
            Expr::If {
                cond,
                then_branch,
                else_branch,
                ..
            } => {
                self.expr(cond);
                self.block(then_branch);
                if let Some(else_branch) = else_branch {
                    self.expr(else_branch);
                }
                None
            }
            Expr::For {
                binding,
                iter,
                body,
                ..
            } => {
                self.expr(iter);
                self.locals.push(HashSet::new());
                self.pattern(binding);
                self.bind_pattern(binding);
                self.block(body);
                self.locals.pop();
                None
            }
            Expr::Match {
                scrutinee, arms, ..
            } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.locals.push(HashSet::new());
                    self.pattern(&mut arm.pattern);
                    self.bind_pattern(&arm.pattern);
                    if let Some(guard) = &mut arm.guard {
                        self.expr(guard);
                    }
                    self.expr(&mut arm.body);
                    self.locals.pop();
                }
                None
            }
            Expr::Closure {
                params,
                return_type,
                body,
                ..
            } => {
                self.locals.push(HashSet::new());
                for param in params {
                    if let Some(ty) = &mut param.ty {
                        self.type_expr(ty);
                    }
                    self.bind(&param.name);
                }
                if let Some(return_type) = return_type {
                    self.type_expr(return_type);
                }
                self.block(body);
                self.locals.pop();
                None
            }
            Expr::Mock { arms, body, .. } => {
                for arm in arms {
                    self.locals.push(HashSet::new());
                    for param in &arm.params {
                        self.bind(param);
                    }
                    self.expr(&mut arm.body);
                    self.locals.pop();
                }
                self.block(body);
                None
            }
            Expr::Html(element) => {
                self.html(element);
                None
            }
            Expr::Return(value, _) => {
                if let Some(value) = value {
                    self.expr(value);
                }
                None
            }
        };
        if let Some(replacement) = replacement {
            *expr = replacement;
        }
    }

    fn params(&mut self, params: &mut [Param]) {
        for param in params.iter_mut() {
            self.type_expr(&mut param.ty);
            if let Some(default) = &mut param.default {
                self.expr(default);
            }
        }
        for param in params.iter() {
            self.bind(&param.name);
        }
    }

    fn signature(&mut self, sig: &mut FnSig) {
        self.type_params.extend(sig.type_params.iter().cloned());
        self.params(&mut sig.params);
        if let Some(return_type) = &mut sig.return_type {
            self.type_expr(return_type);
        }
    }

    fn function(&mut self, function: &mut FnDecl) {
        let outer_type_params = self.type_params.len();
        self.locals.push(HashSet::new());
        self.signature(&mut function.sig);
        self.block(&mut function.body);
        self.locals.pop();
        self.type_params.truncate(outer_type_params);
    }

    fn fields(&mut self, fields: &mut [FieldDecl]) {
        for field in fields {
            self.type_expr(&mut field.ty);
            if let Some(default) = &mut field.default {
                self.expr(default);
            }
        }
    }

    fn signatures(&mut self, signatures: &mut [FnSig]) {
        for sig in signatures {
            let outer_type_params = self.type_params.len();
            self.locals.push(HashSet::new());
            self.signature(sig);
            self.locals.pop();
            self.type_params.truncate(outer_type_params);
        }
    }

    fn item(&mut self, item: &mut Item) {
        self.locals.clear();
        self.type_params.clear();
        match item {
            Item::Use(_) => {}
            Item::Struct(decl) => {
                self.type_params = decl.type_params.clone();
                self.fields(&mut decl.fields);
                decl.name = self.own().internal(&decl.name);
            }
            Item::Enum(decl) => {
                self.type_params = decl.type_params.clone();
                for variant in &mut decl.variants {
                    match &mut variant.kind {
                        VariantKind::Unit => {}
                        VariantKind::Tuple(types) => {
                            for ty in types {
                                self.type_expr(ty);
                            }
                        }
                        VariantKind::Struct(fields) => self.fields(fields),
                    }
                }
                decl.name = self.own().internal(&decl.name);
            }
            Item::Interface(decl) => {
                self.type_params = decl.type_params.clone();
                self.signatures(&mut decl.methods);
                decl.name = self.own().internal(&decl.name);
            }
            Item::Impl(decl) => {
                self.type_params = decl.type_params.clone();
                self.type_name(&mut decl.target, decl.span);
                if let Some(interface) = &mut decl.interface {
                    self.type_name(interface, decl.span);
                }
                for type_arg in &mut decl.interface_type_args {
                    self.type_expr(type_arg);
                }
                for method in &mut decl.methods {
                    self.function(method);
                }
            }
            // A capability is known under its own name everywhere.
            Item::Capability(decl) => self.signatures(&mut decl.methods),
            Item::Fn(function) => {
                self.function(function);
                function.sig.name = self.own().internal(&function.sig.name);
            }
            Item::Test(test) => self.block(&mut test.body),
        }
    }
}

/// The name between the first pair of backticks after `start`.
fn name_after<'a>(message: &'a str, start: &str) -> Option<&'a str> {
    let rest = message.strip_prefix(start)?.strip_prefix('`')?;
    rest.split('`').next()
}

impl Resolution {
    /// A diagnostic of the type checker about a name it does not know, with
    /// where the name lives when a module of the project or of a dependency
    /// has it: the `use` line and the call to write.
    pub(crate) fn explain(&self, diagnostic: Diagnostic) -> Diagnostic {
        let Some(scope) = self.scopes.get(&diagnostic.span.file_id) else {
            return diagnostic;
        };
        let message = diagnostic.message.as_str();

        let unknown_path = name_after(message, "unknown path ").or_else(|| {
            name_after(message, "").filter(|_| message.ends_with(" is not an enum variant"))
        });
        if let Some(path) = unknown_path
            && let Some((qualifier, name)) = path.split_once("::")
            && !name.contains("::")
        {
            return self
                .explain_path(scope, qualifier, name, diagnostic.span)
                .or_else(|| self.explain_name(scope, qualifier, diagnostic.span))
                .unwrap_or(diagnostic);
        }

        let unknown = [
            "unknown identifier ",
            "unknown type ",
            "unknown struct ",
            "unknown enum ",
            "unknown interface ",
            "cannot `impl` unknown type ",
        ]
        .iter()
        .find_map(|start| name_after(message, start));
        match unknown {
            Some(name) => self
                .explain_name(scope, name, diagnostic.span)
                .unwrap_or(diagnostic),
            None => diagnostic,
        }
    }

    fn explain_path(
        &self,
        scope: &FileScope,
        qualifier: &str,
        name: &str,
        span: Span,
    ) -> Option<Diagnostic> {
        let project = &self.project;
        let module = scope.qualifiers.get(qualifier).copied().or_else(|| {
            project
                .importable_from(scope.package)
                .into_iter()
                .find(|module| {
                    project
                        .name_from(scope.package, *module)
                        .is_some_and(|module_name| module_name.qualifier == qualifier)
                })
        })?;
        let info = &project.modules[module];
        let use_path = project.name_from(scope.package, module)?.use_path;
        let functions = ModuleInfo::public_names(&info.functions);
        let help = if functions.is_empty() {
            format!("`{use_path}` has no public functions")
        } else {
            format!(
                "`{use_path}` has the {} {}",
                if functions.len() == 1 {
                    "function"
                } else {
                    "functions"
                },
                list_of(&functions)
            )
        };
        Some(
            Diagnostic::error(
                "modules",
                format!("module `{use_path}` has no function `{name}`"),
                span,
            )
            .with_help(help),
        )
    }

    fn explain_name(&self, scope: &FileScope, name: &str, span: Span) -> Option<Diagnostic> {
        let project = &self.project;
        let candidates: Vec<(usize, Declaration, ModuleName)> = project
            .importable_from(scope.package)
            .into_iter()
            .filter(|module| *module != scope.module)
            .filter_map(|module| {
                let info = &project.modules[module];
                let declaration = info.functions.get(name).or_else(|| info.types.get(name))?;
                Some((
                    module,
                    *declaration,
                    project.name_from(scope.package, module)?,
                ))
            })
            .collect();

        let public: Vec<&(usize, Declaration, ModuleName)> = candidates
            .iter()
            .filter(|(_, declaration, _)| declaration.is_pub)
            .collect();
        let message = format!("`{name}` is not defined in this module");

        let Some((module, declaration, module_name)) =
            public.first().copied().or(candidates.first())
        else {
            let is_module = project
                .importable_from(scope.package)
                .into_iter()
                .filter_map(|module| project.name_from(scope.package, module))
                .find(|module_name| module_name.qualifier == name)?;
            let imported = scope.qualifiers.contains_key(name);
            return Some(
                Diagnostic::error(
                    "modules",
                    format!("`{name}` is a module, not a value"),
                    span,
                )
                .with_help(if imported {
                    format!("its functions are called as `{name}::name(...)`")
                } else {
                    format!(
                        "add `use {}`; its functions are then called as `{name}::name(...)`",
                        is_module.use_path
                    )
                }),
            );
        };
        let (use_path, qualifier) = (&module_name.use_path, &module_name.qualifier);
        let is_function = declaration.kind == ItemKind::Function;
        let is_imported = |module: usize, qualifier: &str| {
            scope.qualifiers.get(qualifier).copied() == Some(module)
        };
        let imported = is_imported(*module, qualifier);

        let help = if !declaration.is_pub {
            let then = if is_function {
                format!(
                    "`{}` and call `{qualifier}::{name}(...)`",
                    project.use_line(scope, *module, None)
                )
            } else {
                format!(
                    "import it with `{}`",
                    project.use_line(scope, *module, Some(name))
                )
            };
            return Some(
                Diagnostic::error(
                    "modules",
                    format!("`{name}` is private to module `{use_path}`"),
                    span,
                )
                .with_help(format!(
                    "only `pub` items are visible outside their folder: declare it `pub {} {name}` in `{use_path}`, then {then}",
                    declaration.kind.keyword()
                )),
            );
        } else if is_function && public.len() > 1 {
            let modules: Vec<&str> = public
                .iter()
                .map(|(_, _, other)| other.use_path.as_str())
                .collect();
            let calls: Vec<String> = public
                .iter()
                .map(|(_, _, other)| format!("`{}::{name}(...)`", other.qualifier))
                .collect();
            let missing: Vec<String> = public
                .iter()
                .filter(|(module, _, other)| !is_imported(*module, &other.qualifier))
                .map(|(module, _, _)| format!("`{}`", project.use_line(scope, *module, None)))
                .collect();
            let needs = if missing.is_empty() {
                String::new()
            } else {
                format!(", after {}", missing.join(" or "))
            };
            format!(
                "`{name}` is a function of the modules {}: call {}{needs}",
                list_of(&modules),
                calls.join(" or ")
            )
        } else if is_function && imported {
            format!(
                "`{name}` is a function of module `{use_path}`: call it as `{qualifier}::{name}(...)`"
            )
        } else if is_function {
            format!(
                "`{name}` is a function of module `{use_path}`: add `{}` and call it as `{qualifier}::{name}(...)`",
                project.use_line(scope, *module, None)
            )
        } else {
            format!(
                "`{name}` is a type of module `{use_path}`: import it by name with `{}`",
                project.use_line(scope, *module, Some(name))
            )
        };
        Some(Diagnostic::error("modules", message, span).with_help(help))
    }
}

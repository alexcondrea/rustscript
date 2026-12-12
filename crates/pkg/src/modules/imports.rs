//! The `use` lines of a file: which modules it may call into and which
//! types it imports by name, and what a line that imports neither is told.

use rsc_diagnostics::{Diagnostic, Span};
use rsc_leafs::{check_imports, leaf_contract};
use rsc_parser::ast::{Item, Module, UseDecl};
use rsc_parser::not_an_import_message;

use super::{FileScope, ItemKind, PackageInfo, Project, ROOT_MODULE_HELP, SHARED_ERROR, list_of};

/// A folder or package and a standard module that one file would both call
/// by `qualifier`.
fn standard_clash(qualifier: &str, earlier: &str, written: &str, import: &UseDecl) -> Diagnostic {
    Diagnostic::error(
        "imports",
        format!("`{qualifier}` names two modules in this file: `{earlier}` and `{written}`"),
        import.span,
    )
    .with_help(format!(
        "a module is called by the last part of its path (`{qualifier}::name(...)`), so a module with the name of a standard module cannot be used in one file together with it: rename the folder or the package"
    ))
}

/// Whether `check_imports` accepts `symbol` of the `use` line `import` of a
/// standard module. A name it rejects has its own error and is not imported,
/// but the names beside it still are.
fn standard_symbol_is_valid(import: &UseDecl, symbol: &str) -> bool {
    let single = UseDecl {
        symbols: vec![symbol.to_string()],
        ..import.clone()
    };
    let line = Module {
        items: vec![Item::Use(single)],
        span: import.span,
    };
    check_imports(&line, &[]).is_empty()
}

impl Project {
    pub(super) fn file_scope(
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
            let errors = check_imports(&line, &[]);
            let known_module = leaf_contract(&written).is_some();
            if let ([_, qualifier], true) = (import.path.as_slice(), known_module) {
                let symbols = if errors.is_empty() {
                    import.symbols.clone()
                } else {
                    import
                        .symbols
                        .iter()
                        .filter(|symbol| standard_symbol_is_valid(import, symbol))
                        .cloned()
                        .collect()
                };
                if let Some(earlier) = scope.standard_symbols.get_mut(&written) {
                    let mut merged: Vec<&str> = earlier.iter().map(String::as_str).collect();
                    for symbol in &import.symbols {
                        if !merged.contains(&symbol.as_str()) {
                            merged.push(symbol);
                        }
                    }
                    let merged = if merged.is_empty() {
                        format!("use {written}")
                    } else {
                        format!("use {written}::{{{}}}", merged.join(", "))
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
                scope
                    .standard_symbols
                    .insert(written.clone(), symbols.clone());
                scope.imported_standard.extend(symbols);
                match scope.qualifiers.get(qualifier) {
                    Some(&earlier) => {
                        let earlier = self
                            .name_from(scope.package, earlier)
                            .map(|name| name.use_path)
                            .unwrap_or_default();
                        diagnostics.push(standard_clash(qualifier, &earlier, &written, import));
                    }
                    None => {
                        scope
                            .standard_qualifiers
                            .insert(qualifier.clone(), written.clone());
                    }
                }
            }
            diagnostics.extend(errors);
            return;
        }

        let target = match package.dependencies.get(first) {
            Some(dependency) => {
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
        // The folder keeps the name after the report, so that the calls of
        // the file are not reported a second time.
        if let Some(standard) = scope.standard_qualifiers.remove(&qualifier) {
            diagnostics.push(standard_clash(&qualifier, &standard, &written, import));
        }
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
        let public_types = info.importable_names();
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
                            "only `pub` items are visible outside their {}: declare it `pub {} {symbol}` in `{written}`",
                            self.place_of(target),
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
            } else if let Some(&is_pub) = info.shared.get(symbol) {
                if !is_pub {
                    let keyword = if symbol == SHARED_ERROR {
                        "struct"
                    } else {
                        "capability"
                    };
                    diagnostics.push(
                        Diagnostic::error(
                            "imports",
                            format!("`{symbol}` is private to module `{written}`"),
                            import.span,
                        )
                        .with_help(format!(
                            "only `pub` items are visible outside their {}: declare it `pub {keyword} {symbol}` in `{written}`",
                            self.place_of(target)
                        )),
                    );
                    continue;
                }
                if symbol != SHARED_ERROR {
                    scope.imported_capabilities.insert(symbol.clone());
                }
                scope
                    .imported_names
                    .entry(target)
                    .or_default()
                    .push(symbol.clone());
            } else if info
                .functions
                .get(symbol)
                .is_some_and(|declaration| declaration.kind == ItemKind::Const)
            {
                diagnostics.push(
                    Diagnostic::error(
                        "imports",
                        format!("`{symbol}` is a const: a const is not imported by name"),
                        import.span,
                    )
                    .with_help(format!(
                        "use it through its module: `{}` and then `{qualifier}::{symbol}`; the braces of a `use` line hold types and capabilities, never consts",
                        use_line_without(symbol)
                    )),
                );
            } else if info.functions.contains_key(symbol) {
                diagnostics.push(
                    Diagnostic::error(
                        "imports",
                        format!("`{symbol}` is a function: a function is not imported by name"),
                        import.span,
                    )
                    .with_help(format!(
                        "call it through its module: `{}` and then `{qualifier}::{symbol}(...)`; the braces of a `use` line hold types and capabilities, never functions",
                        use_line_without(symbol)
                    )),
                );
            } else {
                let what = if info.has_capabilities() {
                    "type or capability"
                } else {
                    "type"
                };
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
                        format!("module `{written}` has no {what} `{symbol}`"),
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
            let message = if dependency.is_leaf {
                format!("package `{name}` has no root contract")
            } else {
                format!("package `{name}` has no code directly in its source folder")
            };
            return Diagnostic::error("imports", message, import.span).with_help(format!(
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
            [] if dependency.is_leaf => format!(
                "`{name}` is a native leaf with one contract: `use {name}` imports what the contract declares; a module of a leaf is a contract file of its own, such as `contract/{wanted}.rsx`"
            ),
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

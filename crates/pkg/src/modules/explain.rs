//! What the type checker says about a name it does not know, turned into
//! where the name lives when another module has it.

use rsc_diagnostics::{Diagnostic, Span};

use super::{Declaration, FileScope, ItemKind, ModuleInfo, ModuleName, Resolution, list_of};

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
        let module = scope
            .qualifiers
            .get(qualifier)
            .copied()
            .or_else(|| project.module_called(scope.package, qualifier, None))?;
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
        let candidates: Vec<(usize, Declaration, &ModuleName)> = project.importable[scope.package]
            .iter()
            .filter(|(_, module)| *module != scope.module)
            .filter_map(|(module_name, module)| {
                let info = &project.modules[*module];
                let declaration = info.functions.get(name).or_else(|| info.types.get(name))?;
                Some((*module, *declaration, module_name))
            })
            .collect();

        let public: Vec<&(usize, Declaration, &ModuleName)> = candidates
            .iter()
            .filter(|(_, declaration, _)| declaration.is_pub)
            .collect();
        let message = format!("`{name}` is not defined in this module");

        let Some((module, declaration, module_name)) =
            public.first().copied().or(candidates.first())
        else {
            let (is_module, _) = project.importable[scope.package]
                .iter()
                .find(|(module_name, _)| module_name.qualifier == name)?;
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
                    "only `pub` items are visible outside their {}: declare it `pub {} {name}` in `{use_path}`, then {then}",
                    project.place_of(*module),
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

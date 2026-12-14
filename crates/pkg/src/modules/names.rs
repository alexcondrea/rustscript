//! The names in the code of a file: every use of a function or type is
//! rewritten to the internal name of what it refers to, and what the module
//! rules forbid is reported with what to write instead.

use std::collections::HashSet;

use rsc_diagnostics::{Diagnostic, Span};
use rsc_parser::ast::{
    Block, CallArg, Expr, FieldDecl, FnDecl, FnSig, HtmlChild, HtmlElement, InterpPart, Item,
    Param, Pattern, Stmt, TypeExpr, VariantKind, VariantPatternKind,
};

use super::{FileScope, ItemKind, ModuleInfo, Project, ROOT_MODULE_HELP};

pub(super) struct Resolver<'a> {
    project: &'a Project,
    scope: &'a FileScope,
    locals: Vec<HashSet<String>>,
    type_params: Vec<String>,
    /// A name of the root module is reported once per file.
    reported_root_names: HashSet<String>,
    /// A capability that is not imported is reported once per file.
    reported_capabilities: HashSet<String>,
    /// A standard name that is not imported is reported once per file; the
    /// list has each with the module a `use` line would take it from.
    pub(super) unimported_standard: Vec<(String, String, Span)>,
    diagnostics: &'a mut Vec<Diagnostic>,
}

/// What a module-qualified name such as `billing::total` refers to.
enum Qualified {
    Function(String),
    Type(String),
}

impl<'a> Resolver<'a> {
    pub(super) fn new(
        project: &'a Project,
        scope: &'a FileScope,
        diagnostics: &'a mut Vec<Diagnostic>,
    ) -> Self {
        Self {
            project,
            scope,
            locals: Vec::new(),
            type_params: Vec::new(),
            reported_root_names: HashSet::new(),
            reported_capabilities: HashSet::new(),
            unimported_standard: Vec::new(),
            diagnostics,
        }
    }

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
            .module_called(self.scope.package, qualifier, Some(self.scope.module))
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

    /// A use of the capability `name`. The capability of another module is
    /// imported by name in every file that uses it, like a type: the top of a
    /// file then says which module an effect comes from.
    fn capability(&mut self, name: &str, span: Span) {
        let Some(&module) = self.project.module_capabilities.get(name) else {
            self.unimported_standard_name(name, span);
            return;
        };
        if module == self.scope.module || self.scope.imported_capabilities.contains(name) {
            return;
        }
        // A package that does not depend on the module cannot name it; the
        // type checker says what it makes of the name.
        let Some(module_name) = self.project.name_from(self.scope.package, module) else {
            return;
        };
        if !self.reported_capabilities.insert(name.to_string()) {
            return;
        }
        let info = &self.project.modules[module];
        let use_line = self.project.use_line(self.scope, module, Some(name));
        let diagnostic = if info.shared.get(name) == Some(&false) {
            Diagnostic::error(
                "modules",
                format!("`{name}` is private to module `{}`", module_name.use_path),
                span,
            )
            .with_help(format!(
                "only `pub` items are visible outside their {}: declare it `pub capability {name}` in `{}`, then import it with `{use_line}`",
                self.project.place_of(module),
                module_name.use_path
            ))
        } else {
            let owner = if self.project.packages[info.package].is_leaf {
                "a package"
            } else {
                "another module"
            };
            Diagnostic::error(
                "modules",
                format!("capability `{name}` is not imported in this file"),
                span,
            )
            .with_help(format!(
                "a capability of {owner} is imported by name, like a type: `{use_line}`"
            ))
        };
        self.diagnostics.push(diagnostic);
    }

    /// A use of `name`, a type or capability of a standard module: the file
    /// imports it by name, like a type of a folder. Reports a name that this
    /// file does not import and has no declaration of its own for.
    fn unimported_standard_name(&mut self, name: &str, span: Span) {
        let Some((modules, is_capability)) = self.project.standard_names.get(name) else {
            return;
        };
        let own = self.own();
        if self.type_params.iter().any(|param| param == name)
            || self.is_local(name)
            || self.scope.imported_standard.contains(name)
            || self
                .scope
                .imported_names
                .values()
                .any(|names| names.iter().any(|imported| imported == name))
            || own.types.contains_key(name)
            || own.shared.contains_key(name)
            || self.project.module_capabilities.contains_key(name)
            || self.project.modules.iter().any(|module| {
                module.package == self.scope.package
                    && module.path.is_empty()
                    && module.types.contains_key(name)
            })
        {
            return;
        }
        let module = self
            .scope
            .standard_symbols
            .keys()
            .find(|used| modules.contains(&used.as_str()))
            .map(String::as_str)
            .unwrap_or(modules[0]);
        if !self.reported_capabilities.insert(name.to_string()) {
            return;
        }
        let mut names: Vec<&str> = self
            .scope
            .standard_symbols
            .get(module)
            .map(|names| names.iter().map(String::as_str).collect())
            .unwrap_or_default();
        names.push(name);
        let use_line = format!("use {module}::{{{}}}", names.join(", "));
        let diagnostic = if *is_capability {
            Diagnostic::error(
                "modules",
                format!("capability `{name}` is not imported in this file"),
                span,
            )
            .with_help(format!(
                "a capability of a standard module is imported by name, like a type: `{use_line}`"
            ))
        } else {
            Diagnostic::error(
                "modules",
                format!("`{name}` is not imported in this file"),
                span,
            )
            .with_help(format!(
                "a type of a standard module is imported by name: `{use_line}`"
            ))
        };
        self.diagnostics.push(diagnostic);
        self.unimported_standard
            .push((module.to_string(), name.to_string(), span));
    }

    /// `mock billing { ... }` or `mock slugify { ... }`: what is named is a
    /// module or one of its functions, and only a capability can be mocked.
    fn mock_of_no_capability(&mut self, name: &str, span: Span) -> bool {
        if self.is_local(name) || self.project.module_capabilities.contains_key(name) {
            return false;
        }
        let module = self.scope.qualifiers.get(name).copied().or_else(|| {
            self.unimported_module(name)
                .filter(|_| !self.own().shared.contains_key(name))
        });
        let (message, module) =
            match module {
                Some(module) => (format!("`{name}` is a module, not a capability"), module),
                None => {
                    let Some(module) =
                        self.scope.qualifiers.values().copied().find(|module| {
                            self.project.modules[*module].functions.contains_key(name)
                        })
                    else {
                        return false;
                    };
                    let use_path = self
                        .project
                        .name_from(self.scope.package, module)
                        .map(|module_name| module_name.use_path)
                        .unwrap_or_default();
                    (
                        format!("`{name}` is a function of module `{use_path}`, not a capability"),
                        module,
                    )
                }
            };
        let info = &self.project.modules[module];
        let mut capabilities: Vec<&str> = info
            .shared
            .iter()
            .filter(|(shared, is_pub)| **is_pub && shared.as_str() != super::SHARED_ERROR)
            .map(|(shared, _)| shared.as_str())
            .collect();
        capabilities.sort_unstable();
        let help = match capabilities.first() {
            Some(capability) => format!(
                "only the methods of a capability can be replaced in a test, as in `mock {capability} {{ ... }} in {{ ... }}`; a function of a module is called as it is"
            ),
            None if self.project.packages[info.package].is_leaf => "only the methods of a capability can be replaced in a test; a plain function of a leaf is pure, so a test calls it as it is".to_string(),
            None => "only the methods of a capability can be replaced in a test; a function of a module is called as it is".to_string(),
        };
        self.diagnostics
            .push(Diagnostic::error("modules", message, span).with_help(help));
        true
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
                } else {
                    let written = name.clone();
                    self.unimported_standard_name(&written, span);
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
                    "add `{}` at the top of the file; `{written}{}` then {}",
                    self.project.use_line(self.scope, module, None),
                    if declaration.kind == ItemKind::Const {
                        ""
                    } else {
                        "(...)"
                    },
                    if declaration.kind == ItemKind::Const {
                        "is the value"
                    } else {
                        "calls the function"
                    }
                )),
            );
        } else if !declaration.is_pub && declaration.kind == ItemKind::Const {
            self.diagnostics.push(
                Diagnostic::error(
                    "modules",
                    format!("const `{name}` is private to module `{use_path}`"),
                    span,
                )
                .with_help(format!(
                    "only `pub` consts can be used from another {}: declare it `pub const {name}` in `{use_path}`",
                    self.project.place_of(module)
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
                    "only `pub` functions can be called from another {}: declare it `pub fn {name}` in `{use_path}`",
                    self.project.place_of(module)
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
        let is_const = own
            .functions
            .get(name)
            .is_some_and(|declaration| declaration.kind == ItemKind::Const);
        let found = if own.types.contains_key(name) {
            Qualified::Type(own.internal(name))
        } else if own.functions.contains_key(name) && !as_type {
            Qualified::Function(own.internal(name))
        } else {
            return None;
        };
        let (what, plain) = match found {
            Qualified::Type(_) => ("a type", format!("`{name}`")),
            Qualified::Function(_) if is_const => ("a const", format!("`{name}`")),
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
                } else {
                    let first = path[0].clone();
                    self.unimported_standard_name(&first, span);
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
                    } else {
                        self.unimported_standard_name(&first, span);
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
                        } else {
                            self.capability(&written, span);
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
                                } else {
                                    self.unimported_standard_name(&first, span);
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
                capabilities,
                body,
                span,
            } => {
                for capability in capabilities.iter() {
                    self.capability(capability, *span);
                }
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
            Expr::Mock {
                capability,
                arms,
                body,
                span,
            } => {
                let (written, span) = (capability.clone(), *span);
                let no_capability = self.mock_of_no_capability(&written, span);
                if !no_capability {
                    self.capability(&written, span);
                }
                for arm in arms {
                    self.locals.push(HashSet::new());
                    for param in &arm.params {
                        self.bind(param);
                    }
                    self.expr(&mut arm.body);
                    self.locals.pop();
                }
                self.block(body);
                // Reported above: what is left to check is the code that the
                // `mock` wraps.
                no_capability.then(|| {
                    Expr::Block(std::mem::replace(
                        body,
                        Block {
                            stmts: Vec::new(),
                            tail: None,
                            span,
                        },
                    ))
                })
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
        for capability in &sig.capabilities {
            self.capability(capability, sig.span);
        }
        self.type_params.extend(sig.type_params.iter().cloned());
        self.params(&mut sig.params);
        if let Some(return_type) = &mut sig.return_type {
            self.type_expr(return_type);
        }
        for requirement in &mut sig.requires {
            self.expr(&mut requirement.condition);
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

    pub(super) fn item(&mut self, item: &mut Item) {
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
            Item::Const(decl) => {
                self.type_expr(&mut decl.ty);
                self.expr(&mut decl.value);
                decl.name = self.own().internal(&decl.name);
            }
            Item::Fn(function) => {
                self.function(function);
                function.sig.name = self.own().internal(&function.sig.name);
            }
            // Reported by the type checker: only a leaf contract declares one,
            // and the loader has given those a body by now.
            Item::FnSig(sig) => self.signatures(std::slice::from_mut(sig)),
            Item::Test(test) => self.block(&mut test.body),
        }
    }
}

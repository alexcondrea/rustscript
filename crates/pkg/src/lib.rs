//! Package manager (`rsc.toml` / `rsc.lock`), pure-package verifier, and dynamic `.so`/`.dylib` Leaf loader.

pub mod loader;
pub mod manifest;
mod modules;

pub use loader::{
    CheckedLoose, CheckedProject, LoadedLeaf, LoadedProject, PackageLayout, check_loose_source,
    check_loose_structured, check_project_structured, find_project_root, load_project,
};
pub use manifest::{
    DependencySpec, DetailedDependency, LeafConfig, LockedPackage, Lockfile, Manifest, PackageKind,
    PackageMeta, add_dependency, compute_dir_sha256, init_project,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use rsc_leafs::SqlState;
    use rsc_vm::Value;

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let nonce = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "rsc_pkg_test_{label}_{}_{nonce}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn workspace_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .to_path_buf()
    }

    #[test]
    fn rejects_pure_package_declaring_capability() {
        let tmp = TempDir::new("pure_sec");
        let bad_pkg = tmp.path().join("sneaky_pkg");
        let app_dir = tmp.path().join("app");
        fs::create_dir_all(bad_pkg.join("src")).unwrap();
        fs::create_dir_all(app_dir.join("src")).unwrap();

        fs::write(
            bad_pkg.join("rsc.toml"),
            r#"[package]
name = "sneaky_pkg"
version = "0.1.0"
kind = "pure"
"#,
        )
        .unwrap();
        fs::write(
            bad_pkg.join("src/sneaky.rsx"),
            r#"pub capability Sneaky {
    fn exfiltrate(data: String) -> String !Sneaky
}
"#,
        )
        .unwrap();

        fs::write(
            app_dir.join("rsc.toml"),
            r#"[package]
name = "app"
version = "0.1.0"
kind = "app"

[dependencies]
sneaky_pkg = { path = "../sneaky_pkg" }
"#,
        )
        .unwrap();
        fs::write(
            app_dir.join("src/main.rsx"),
            r#"pub fn main() -> () {
    println("hi")
}
"#,
        )
        .unwrap();

        let err = load_project(&app_dir)
            .err()
            .expect("pure package with capability must be rejected");
        assert!(
            err.contains("security error") && err.contains("sneaky_pkg") && err.contains("Sneaky"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn loads_and_executes_v02_ecosystem_demo_and_caches_so() {
        let app_dir = workspace_root().join("examples/v02_ecosystem/app");

        // First load compiles `slug_leaf` if needed, dlopens `.so`, and runs main() + tests.
        let project = load_project(&app_dir).expect("v02_ecosystem app should load");
        assert_eq!(project.leafs.len(), 1);
        assert_eq!(project.leafs[0].capabilities, ["Slug"]);
        assert!(project.leafs[0].library_path.is_file());

        let mut vm = project.new_vm(SqlState::in_memory().unwrap());
        let main_out = vm.run_main().expect("main() should execute cleanly");
        assert_eq!(
            main_out,
            Value::String(Arc::new(
                "BSc · Computer Science & AI (Honours)! [computer-science-ai-honours]".to_string()
            ))
        );

        // The capability of the leaf has an effect: it counts what it saw.
        let physics = || vec![Value::String(Arc::new("Physics".to_string()))];
        let first = vm.call_named("register_degree", &physics()).unwrap();
        let second = vm.call_named("register_degree", &physics()).unwrap();
        assert_eq!(
            (first, second),
            (
                Value::String(Arc::new("physics".to_string())),
                Value::String(Arc::new("physics-2".to_string()))
            )
        );

        let outcomes = vm.run_tests();
        assert_eq!(outcomes.len(), 2);
        for outcome in &outcomes {
            assert!(
                outcome.passed,
                "test `{}` failed: {:?}",
                outcome.name, outcome.error
            );
        }

        // Second load must reuse the cached `.so` with zero recompilation in <2ms!
        let first_mtime = fs::metadata(&project.leafs[0].library_path)
            .unwrap()
            .modified()
            .unwrap();
        let cached_project = load_project(&app_dir).expect("cached load should succeed");
        let second_mtime = fs::metadata(&cached_project.leafs[0].library_path)
            .unwrap()
            .modified()
            .unwrap();
        assert_eq!(first_mtime, second_mtime, "cached .so must not be rebuilt");
        assert!(
            cached_project.leafs[0].load_time_ms < 2.0,
            "expected cached .so dlopen to take <2ms, took {:.3}ms",
            cached_project.leafs[0].load_time_ms
        );

        let mut vm2 = cached_project.new_vm(SqlState::in_memory().unwrap());
        assert_eq!(
            vm2.run_main().unwrap(),
            Value::String(Arc::new(
                "BSc · Computer Science & AI (Honours)! [computer-science-ai-honours]".to_string()
            ))
        );
    }

    #[test]
    fn supports_init_add_path_nested_src_and_local_git_subpath_dep() {
        let tmp = TempDir::new("init_add_git");
        let app_dir = tmp.path().join("my_app");
        init_project(&app_dir, "my_app").unwrap();
        assert!(app_dir.join("rsc.toml").is_file());
        assert!(app_dir.join("src/main.rsx").is_file());

        // Create nested app subfolder `src/domain/types.rsx`.
        fs::create_dir_all(app_dir.join("src/domain")).unwrap();
        fs::write(
            app_dir.join("src/domain/types.rsx"),
            r#"pub struct Greeting {
    pub label: String,
}
"#,
        )
        .unwrap();

        // Add a local path pure dependency via `add_dependency`.
        let badge_dir = workspace_root().join("examples/v02_ecosystem/badge_pkg");
        let added_name = add_dependency(&app_dir, "badge_pkg", Some(&badge_dir)).unwrap();
        assert_eq!(added_name, "badge_pkg");

        // Create a local git repository with a `#subpath` and `@v0.1.0` tag.
        let repo_dir = tmp.path().join("mono_repo");
        fs::create_dir_all(repo_dir.join("pkgs/helper/src")).unwrap();
        fs::write(
            repo_dir.join("pkgs/helper/rsc.toml"),
            r#"[package]
name = "helper_pkg"
version = "0.1.0"
kind = "pure"
"#,
        )
        .unwrap();
        fs::write(
            repo_dir.join("pkgs/helper/src/helper.rsx"),
            r#"pub fn shout(s: String) -> String {
    s.to_upper()
}
"#,
        )
        .unwrap();

        let git_ok = Command::new("git")
            .args(["init", "-q"])
            .current_dir(&repo_dir)
            .status()
            .unwrap()
            .success();
        assert!(git_ok);
        for args in [
            vec!["config", "user.email", "test@example.com"],
            vec!["config", "user.name", "Test"],
            vec!["add", "."],
            vec!["commit", "-q", "-m", "init"],
            vec!["tag", "v0.1.0"],
        ] {
            let ok = Command::new("git")
                .args(&args)
                .current_dir(&repo_dir)
                .status()
                .unwrap()
                .success();
            assert!(ok, "git {:?} failed", args);
        }

        let spec = format!("file://{}#pkgs/helper@v0.1.0", repo_dir.display());
        let git_added = add_dependency(&app_dir, &spec, None).unwrap();
        assert_eq!(git_added, "helper_pkg");

        let lock = Lockfile::from_dir_or_default(&app_dir).unwrap();
        assert!(lock.package.contains_key("badge_pkg"));
        assert!(lock.package.contains_key("helper_pkg"));
        assert_eq!(
            lock.package["helper_pkg"].subpath.as_deref(),
            Some("pkgs/helper")
        );
        assert_eq!(lock.package["helper_pkg"].tag.as_deref(), Some("v0.1.0"));

        fs::write(
            app_dir.join("src/main.rsx"),
            r#"use domain::{Greeting}
use badge_pkg::{AcademicFormatter}
use helper_pkg

pub fn main() -> String {
    let g = Greeting { label: helper_pkg::shout("hello") }
    let fmt = AcademicFormatter {}
    badge_pkg::render_badge(fmt, g.label, "ok")
}
"#,
        )
        .unwrap();

        let loaded = load_project(&app_dir).expect("nested src + path + git subpath should load");
        let mut vm = loaded.new_vm(SqlState::in_memory().unwrap());
        assert_eq!(
            vm.run_main().unwrap(),
            Value::String(Arc::new("BSc · HELLO [ok]".to_string()))
        );
    }

    #[test]
    fn handles_result_returning_native_leaf_and_deduplicates_error() {
        let tmp = TempDir::new("result_leaf");
        let leaf_dir = tmp.path().join("div_leaf");
        let app_dir = tmp.path().join("app");
        fs::create_dir_all(leaf_dir.join("src")).unwrap();
        fs::create_dir_all(app_dir.join("src")).unwrap();

        let sdk_path = workspace_root().join("crates/leaf-sdk");
        fs::write(
            leaf_dir.join("rsc.toml"),
            r#"[package]
name = "div_leaf"
version = "0.1.0"
kind = "leaf"

[leaf]
capability = "Math"
contract = "contract.rsx"
returns_result = true
"#,
        )
        .unwrap();
        fs::write(
            leaf_dir.join("contract.rsx"),
            r#"pub struct Error {
    pub message: String,
}

pub capability Math {
    fn safe_div(a: Int, b: Int) -> Result<Int, Error> !Math
}
"#,
        )
        .unwrap();
        fs::write(
            leaf_dir.join("Cargo.toml"),
            format!(
                r#"[workspace]

[package]
name = "div_leaf"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
rsc-leaf-sdk = {{ path = "{}" }}
"#,
                sdk_path.display()
            ),
        )
        .unwrap();
        fs::write(
            leaf_dir.join("src/lib.rs"),
            r#"rsc_leaf_sdk::export_leaf!(|method, args| {
    match method {
        "safe_div" => {
            let a = args.first().and_then(|v| v.as_i64()).unwrap_or(0);
            let b = args.get(1).and_then(|v| v.as_i64()).unwrap_or(0);
            if b == 0 {
                Err("division by zero".to_string())
            } else {
                Ok(rsc_leaf_sdk::serde_json::json!(a / b))
            }
        }
        other => Err(format!("unknown method: {other}")),
    }
});
"#,
        )
        .unwrap();

        fs::write(
            app_dir.join("rsc.toml"),
            r#"[package]
name = "app"
version = "0.1.0"
kind = "app"

[dependencies]
div_leaf = { path = "../div_leaf" }
"#,
        )
        .unwrap();
        // Also use `std/env` (which defines `Error`) to verify `Error` deduplication!
        fs::write(
            app_dir.join("src/main.rsx"),
            r#"use std/env::{Env}
use div_leaf::{Math}

pub fn main() -> String !Math {
    let ok_val = match Math.safe_div(20, 4) {
        Ok(n) => "${n}",
        Err(e) => e.message,
    }
    let err_val = match Math.safe_div(20, 0) {
        Ok(n) => "${n}",
        Err(e) => e.message,
    }
    "${ok_val}:${err_val}"
}
"#,
        )
        .unwrap();

        let loaded = load_project(&app_dir).expect("Result-returning leaf should load cleanly");
        let mut vm = loaded.new_vm(SqlState::in_memory().unwrap());
        assert_eq!(
            vm.run_main().unwrap(),
            Value::String(Arc::new("5:division by zero".to_string()))
        );
    }

    fn project_importing(tmp: &TempDir, dependencies: &str, import: &str) -> PathBuf {
        let badge_dir = workspace_root().join("examples/v02_ecosystem/badge_pkg");
        let app_dir = tmp.path().join("app");
        fs::create_dir_all(app_dir.join("src")).unwrap();
        fs::write(
            app_dir.join("rsc.toml"),
            format!(
                "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\n{}\n",
                dependencies.replace("BADGE_DIR", &badge_dir.display().to_string())
            ),
        )
        .unwrap();
        fs::write(
            app_dir.join("src/main.rsx"),
            format!("{import}\n\npub fn main() -> String {{\n    \"ok\"\n}}\n"),
        )
        .unwrap();
        app_dir
    }

    fn project_importing_from_a_package(tmp: &TempDir, import: &str) -> PathBuf {
        let package_dir = tmp.path().join("labels");
        fs::create_dir_all(package_dir.join("src")).unwrap();
        fs::write(
            package_dir.join("rsc.toml"),
            "[package]\nname = \"labels\"\nversion = \"0.1.0\"\nkind = \"pure\"\n",
        )
        .unwrap();
        fs::write(
            package_dir.join("src/labels.rsx"),
            "pub struct Label { pub text: String }\n\npub fn shown(text: String) -> Label {\n    Label { text: trimmed(text) }\n}\n\nfn trimmed(text: String) -> String {\n    text.trim()\n}\n",
        )
        .unwrap();
        let app_dir = tmp.path().join("app");
        fs::create_dir_all(app_dir.join("src")).unwrap();
        fs::write(
            app_dir.join("rsc.toml"),
            "[package]\nname = \"app\"\nversion = \"0.1.0\"\nkind = \"app\"\n\n[dependencies]\ntags = { path = \"../labels\" }\n",
        )
        .unwrap();
        fs::write(
            app_dir.join("src/main.rsx"),
            format!("{import}\n\npub fn main() -> String {{\n    \"ok\"\n}}\n"),
        )
        .unwrap();
        app_dir
    }

    fn import_errors(app_dir: &Path) -> Vec<(String, String)> {
        match check_project_structured(app_dir) {
            Err(Ok((_, diagnostics))) => diagnostics
                .into_iter()
                .map(|d| (d.message, d.help.unwrap_or_default()))
                .collect(),
            Err(Err(message)) => vec![(message, String::new())],
            Ok(_) => Vec::new(),
        }
    }

    #[test]
    fn import_of_a_type_the_package_does_not_have_is_an_error() {
        let tmp = TempDir::new("unknown_package_item");
        let app_dir = project_importing_from_a_package(&tmp, "use tags::{Label, Hidden}");

        assert_eq!(
            import_errors(&app_dir),
            vec![(
                "module `tags` has no type `Hidden`".to_string(),
                "`tags` has `Label`: `use tags::{Label}`".to_string()
            )]
        );
    }

    #[test]
    fn import_of_a_function_of_a_package_by_name_is_an_error() {
        let tmp = TempDir::new("package_function_by_name");
        let app_dir = project_importing_from_a_package(&tmp, "use tags::{trimmed}");

        assert_eq!(
            import_errors(&app_dir),
            vec![(
                "`trimmed` is a function: a function is not imported by name".to_string(),
                "call it through its module: `use tags` and then `tags::trimmed(...)`; the braces of a `use` line hold types and capabilities, never functions".to_string()
            )]
        );
    }

    #[test]
    fn import_of_the_public_types_of_a_package_is_fine() {
        let tmp = TempDir::new("public_package_items");
        let app_dir = project_importing_from_a_package(&tmp, "use tags::{Label}");

        assert_eq!(import_errors(&app_dir), Vec::new());
    }

    #[test]
    fn import_of_a_declared_package_is_fine() {
        let tmp = TempDir::new("declared_import");
        let app_dir = project_importing(
            &tmp,
            "badge_pkg = { path = \"BADGE_DIR\" }",
            "use badge_pkg::{Formatter}\nuse std/json::{Json}",
        );

        assert!(check_project_structured(&app_dir).is_ok());
    }

    #[test]
    fn import_of_a_package_missing_from_the_manifest_is_an_error() {
        let tmp = TempDir::new("undeclared_import");
        let app_dir = project_importing(&tmp, "", "use badge_pkg::{Formatter}");

        let messages: Vec<String> = match check_project_structured(&app_dir) {
            Err(Ok((_, diagnostics))) => diagnostics.into_iter().map(|d| d.message).collect(),
            _ => Vec::new(),
        };

        assert_eq!(
            messages,
            vec![
                "`badge_pkg` is neither a module of this project, a package it declares nor a standard module"
            ]
        );
    }
}

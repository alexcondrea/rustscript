//! `rsc.toml` manifest, `rsc.lock` lockfile, `rsc init`, and `rsc add` implementation.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Package classification in `rsc.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PackageKind {
    #[default]
    App,
    Pure,
    Leaf,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageMeta {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub kind: PackageKind,
}

fn default_version() -> String {
    "0.1.0".to_string()
}

fn default_contract_path() -> String {
    "contract.rsx".to_string()
}

/// `[leaf]` section of a package with `kind = "leaf"`. Every key has a
/// default, so the section may be left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeafConfig {
    /// The capability whose methods a library of interface 1 answers by
    /// their bare name. A leaf may have none, or declare more in its
    /// contract.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability: Option<String>,
    /// The contract of the root module. A file `query.rsx` in the folder
    /// named like the contract without `.rsx` (`contract/`) is the contract
    /// of the module `query`.
    #[serde(default = "default_contract_path")]
    pub contract: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crate_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns_result: Option<bool>,
}

impl Default for LeafConfig {
    fn default() -> Self {
        Self {
            capability: None,
            contract: default_contract_path(),
            crate_name: None,
            returns_result: None,
        }
    }
}

/// Dependency entry in `[dependencies]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum DependencySpec {
    Detailed(DetailedDependency),
    Path(String),
}

impl DependencySpec {
    pub fn as_detailed(&self) -> DetailedDependency {
        match self {
            DependencySpec::Detailed(d) => d.clone(),
            DependencySpec::Path(p) => DetailedDependency {
                path: Some(p.clone()),
                ..Default::default()
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DetailedDependency {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
}

/// Parsed `rsc.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub package: PackageMeta,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leaf: Option<LeafConfig>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, DependencySpec>,
}

impl Manifest {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let manifest: Self = toml::from_str(raw).map_err(|e| format!("invalid `rsc.toml`: {e}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// The `[leaf]` section, with its defaults where the manifest has none.
    pub fn leaf_config(&self) -> LeafConfig {
        self.leaf.clone().unwrap_or_default()
    }

    pub fn from_dir(dir: &Path) -> Result<Self, String> {
        let path = dir.join("rsc.toml");
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
        Self::parse(&raw).map_err(|e| format!("in `{}`: {e}", path.display()))
    }

    pub fn write_to_dir(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join("rsc.toml");
        let serialized = self.to_toml_string()?;
        fs::write(&path, serialized)
            .map_err(|e| format!("failed to write `{}`: {e}", path.display()))
    }

    pub fn to_toml_string(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| format!("failed to serialize `rsc.toml`: {e}"))
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.package.name.trim().is_empty() {
            return Err("`[package].name` cannot be empty".to_string());
        }
        match self.package.kind {
            PackageKind::Leaf => {
                let capability = self.leaf.as_ref().and_then(|leaf| leaf.capability.as_ref());
                if capability.is_some_and(|capability| capability.trim().is_empty()) {
                    return Err(format!(
                        "package `{}` has empty `[leaf].capability`: name the capability or remove the key",
                        self.package.name
                    ));
                }
            }
            PackageKind::App | PackageKind::Pure => {
                if self.leaf.is_some() {
                    return Err(format!(
                        "package `{}` has `[leaf]` section, which is only allowed when `kind = \"leaf\"`",
                        self.package.name
                    ));
                }
            }
        }
        Ok(())
    }
}

fn default_lock_version() -> u32 {
    1
}

/// Deterministic `rsc.lock` lockfile recording resolved sources and SHA-256 digests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lockfile {
    #[serde(default = "default_lock_version")]
    pub version: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub package: BTreeMap<String, LockedPackage>,
}

impl Default for Lockfile {
    fn default() -> Self {
        Self {
            version: default_lock_version(),
            package: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedPackage {
    pub name: String,
    pub version: String,
    pub kind: PackageKind,
    pub source: String,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subpath: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
}

impl Lockfile {
    pub fn from_dir_or_default(dir: &Path) -> Result<Self, String> {
        let path = dir.join("rsc.lock");
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&path)
            .map_err(|e| format!("failed to read `{}`: {e}", path.display()))?;
        toml::from_str(&raw).map_err(|e| format!("invalid `{}`: {e}", path.display()))
    }

    pub fn write_to_dir(&self, dir: &Path) -> Result<(), String> {
        let path = dir.join("rsc.lock");
        let body = toml::to_string_pretty(self)
            .map_err(|e| format!("failed to serialize `rsc.lock`: {e}"))?;
        let content = format!("# Auto-generated by `rsc` — do not edit by hand.\n{body}");
        fs::write(&path, content).map_err(|e| format!("failed to write `{}`: {e}", path.display()))
    }
}

/// Initializes a new RustScript application project in `dir` with `rsc.toml` and `src/main.rsx`.
pub fn init_project(dir: &Path, name: &str) -> Result<(), String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("project name cannot be empty".to_string());
    }
    let manifest_path = dir.join("rsc.toml");
    if manifest_path.exists() {
        return Err(format!(
            "`{}` already exists in `{}`",
            manifest_path.display(),
            dir.display()
        ));
    }

    fs::create_dir_all(dir.join("src")).map_err(|e| {
        format!(
            "failed to create project directory `{}`: {e}",
            dir.display()
        )
    })?;

    let manifest = Manifest {
        package: PackageMeta {
            name: trimmed.to_string(),
            version: "0.1.0".to_string(),
            kind: PackageKind::App,
        },
        leaf: None,
        dependencies: BTreeMap::new(),
    };
    manifest.write_to_dir(dir)?;

    let main_rsx = dir.join("src/main.rsx");
    if !main_rsx.exists() {
        let starter =
            format!("pub fn main() -> () {{\n    println(\"Hello from {trimmed}!\")\n}}\n");
        fs::write(&main_rsx, starter)
            .map_err(|e| format!("failed to write `{}`: {e}", main_rsx.display()))?;
    }
    Ok(())
}

/// Adds a local path or git dependency to `<project_dir>/rsc.toml` and `<project_dir>/rsc.lock`.
///
/// - When `path_opt` is `Some(dep_path)`, registers `{ path = "..." }` and hashes the directory.
/// - When `path_opt` is `None`, parses `spec` (`<org>/<repo>[#<subpath>][@<tag>]` or a full git URL),
///   clones via `git clone --depth 1` into `.rsc/deps/<pkg_name>`, verifies `rsc.toml`,
///   and records the dependency + SHA-256 lock entry.
pub fn add_dependency(
    project_dir: &Path,
    spec: &str,
    path_opt: Option<&Path>,
) -> Result<String, String> {
    let mut manifest = Manifest::from_dir(project_dir)?;
    let mut lockfile = Lockfile::from_dir_or_default(project_dir)?;

    if let Some(raw_path) = path_opt {
        let resolved = if raw_path.is_relative() {
            project_dir.join(raw_path)
        } else {
            raw_path.to_path_buf()
        };
        let dep_manifest = Manifest::from_dir(&resolved)?;
        let dep_name = dep_manifest.package.name.clone();
        let path_str = raw_path.to_string_lossy().to_string();
        let sha256 = compute_dir_sha256(&resolved)?;

        manifest.dependencies.insert(
            dep_name.clone(),
            DependencySpec::Detailed(DetailedDependency {
                path: Some(path_str.clone()),
                ..Default::default()
            }),
        );
        lockfile.package.insert(
            dep_name.clone(),
            LockedPackage {
                name: dep_name.clone(),
                version: dep_manifest.package.version.clone(),
                kind: dep_manifest.package.kind,
                source: format!("path:{path_str}"),
                sha256,
                git: None,
                subpath: None,
                tag: None,
            },
        );
        manifest.write_to_dir(project_dir)?;
        lockfile.write_to_dir(project_dir)?;
        return Ok(dep_name);
    }

    let git_spec = parse_git_spec(spec)?;
    let deps_root = project_dir.join(".rsc").join("deps");
    fs::create_dir_all(&deps_root)
        .map_err(|e| format!("failed to create `{}`: {e}", deps_root.display()))?;

    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let staging_dir = deps_root.join(format!(".staging-{}-{nonce}", std::process::id()));
    if staging_dir.exists() {
        let _ = fs::remove_dir_all(&staging_dir);
    }

    if let Err(err) = clone_git_repo(&git_spec, &staging_dir) {
        let _ = fs::remove_dir_all(&staging_dir);
        return Err(err);
    }

    let pkg_in_staging =
        resolve_subpath(&staging_dir, git_spec.subpath.as_deref()).inspect_err(|_| {
            let _ = fs::remove_dir_all(&staging_dir);
        })?;

    let dep_manifest = Manifest::from_dir(&pkg_in_staging).inspect_err(|_| {
        let _ = fs::remove_dir_all(&staging_dir);
    })?;
    let dep_name = dep_manifest.package.name.clone();

    let final_clone_dir = deps_root.join(&dep_name);
    if final_clone_dir.exists() {
        fs::remove_dir_all(&final_clone_dir).map_err(|e| {
            let _ = fs::remove_dir_all(&staging_dir);
            format!(
                "failed to replace existing dependency `{}`: {e}",
                final_clone_dir.display()
            )
        })?;
    }
    fs::rename(&staging_dir, &final_clone_dir).map_err(|e| {
        let _ = fs::remove_dir_all(&staging_dir);
        format!(
            "failed to move cloned dependency to `{}`: {e}",
            final_clone_dir.display()
        )
    })?;

    let final_pkg_dir = resolve_subpath(&final_clone_dir, git_spec.subpath.as_deref())?;
    let sha256 = compute_dir_sha256(&final_pkg_dir)?;

    manifest.dependencies.insert(
        dep_name.clone(),
        DependencySpec::Detailed(DetailedDependency {
            git: Some(git_spec.url.clone()),
            subpath: git_spec.subpath.clone(),
            tag: git_spec.tag.clone(),
            ..Default::default()
        }),
    );
    lockfile.package.insert(
        dep_name.clone(),
        LockedPackage {
            name: dep_name.clone(),
            version: dep_manifest.package.version,
            kind: dep_manifest.package.kind,
            source: "git".to_string(),
            sha256,
            git: Some(git_spec.url),
            subpath: git_spec.subpath,
            tag: git_spec.tag,
        },
    );

    manifest.write_to_dir(project_dir)?;
    lockfile.write_to_dir(project_dir)?;
    Ok(dep_name)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GitSpec {
    pub url: String,
    pub subpath: Option<String>,
    pub tag: Option<String>,
}

pub(crate) fn parse_git_spec(raw: &str) -> Result<GitSpec, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("dependency spec cannot be empty".to_string());
    }

    // Ignore `@` in `git@host:...` or scheme prefixes when scanning for `#subpath` and `@tag`.
    let scan_start = if let Some(idx) = trimmed.find("://") {
        let rest = &trimmed[idx + 3..];
        idx + 3 + rest.find('/').unwrap_or(rest.len())
    } else if let Some(rest_idx) = trimmed.find(':') {
        rest_idx + 1
    } else {
        0
    };

    let (prefix, suffix) = trimmed.split_at(scan_start);
    let mut cut = suffix.len();
    for (idx, ch) in suffix.char_indices() {
        if ch == '#' || ch == '@' {
            cut = idx;
            break;
        }
    }
    let base = format!("{prefix}{}", &suffix[..cut]);
    let mut rest = &suffix[cut..];

    let mut subpath: Option<String> = None;
    let mut tag: Option<String> = None;
    while !rest.is_empty() {
        let sigil = rest.chars().next().unwrap();
        let after = &rest[sigil.len_utf8()..];
        let next_pos = after.find(['#', '@']).unwrap_or(after.len());
        let val = after[..next_pos].trim();
        if val.is_empty() {
            return Err(format!(
                "empty `{sigil}` qualifier in dependency spec `{raw}`"
            ));
        }
        match sigil {
            '#' => subpath = Some(val.trim_matches('/').to_string()),
            '@' => tag = Some(val.to_string()),
            _ => unreachable!(),
        }
        rest = &after[next_pos..];
    }

    let url = if base.contains("://") || base.starts_with("git@") {
        base
    } else {
        let parts: Vec<&str> = base.split('/').collect();
        if parts.len() != 2 || parts[0].is_empty() || parts[1].is_empty() {
            return Err(format!(
                "invalid dependency spec `{raw}`: expected `<org>/<repo>[#subpath][@tag]` or a git URL"
            ));
        }
        let repo = parts[1].strip_suffix(".git").unwrap_or(parts[1]);
        format!("https://github.com/{}/{repo}.git", parts[0])
    };

    Ok(GitSpec { url, subpath, tag })
}

pub(crate) fn clone_git_repo(spec: &GitSpec, dest: &Path) -> Result<(), String> {
    let mut cmd = Command::new("git");
    cmd.arg("clone").arg("--depth").arg("1");
    if let Some(tag) = &spec.tag {
        cmd.arg("--branch").arg(tag);
    }
    cmd.arg(&spec.url).arg(dest);

    let output = cmd
        .output()
        .map_err(|e| format!("failed to invoke `git clone`: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "`git clone {}` failed (exit {}):\n{}",
            spec.url,
            output.status,
            stderr.trim()
        ));
    }
    Ok(())
}

pub(crate) fn resolve_subpath(root: &Path, subpath: Option<&str>) -> Result<PathBuf, String> {
    let Some(sub) = subpath else {
        return Ok(root.to_path_buf());
    };
    let rel = Path::new(sub);
    for comp in rel.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            _ => {
                return Err(format!(
                    "invalid dependency subpath `{sub}`: parent or root path components are not allowed"
                ));
            }
        }
    }
    let joined = root.join(rel);
    if !joined.exists() {
        return Err(format!(
            "dependency subpath `{sub}` does not exist in `{}`",
            root.display()
        ));
    }
    Ok(joined)
}

/// Computes a deterministic SHA-256 digest over all package source/manifest files in `dir`.
pub fn compute_dir_sha256(dir: &Path) -> Result<String, String> {
    if !dir.exists() {
        return Err(format!("directory `{}` does not exist", dir.display()));
    }
    let mut files = Vec::new();
    collect_hash_files(dir, dir, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    for (rel, full) in files {
        let bytes = fs::read(&full)
            .map_err(|e| format!("failed to read `{}` for hashing: {e}", full.display()))?;
        hasher.update(rel.as_bytes());
        hasher.update([0u8]);
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn collect_hash_files(
    root: &Path,
    cur: &Path,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let entries =
        fs::read_dir(cur).map_err(|e| format!("failed to read `{}`: {e}", cur.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("directory entry error: {e}"))?;
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if matches!(name, ".git" | ".rsc" | "target" | "node_modules") {
            continue;
        }
        if path.is_dir() {
            collect_hash_files(root, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, path));
        }
    }
    Ok(())
}

//! Single-binary standalone executable bundler (`rsc build`) and self-extractor.
//!
//! Appends a compact binary archive (`app/` `.rsx` sources, prebuilt `.so`/`.dylib`
//! Capability Leafs, and optional `static/` web assets) plus a 56-byte trailer
//! (`[sha256: 32B][archive_len: u64 LE][b"RSC_STANDALONE03"]`) onto a copy of the
//! `rsc` native runtime binary.

use std::collections::{HashMap, HashSet};
use std::env;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use rsc_leafs::{SqlState, attach_std_leafs, serve_http};
use rsc_pkg::{Manifest, PackageLayout, find_project_root, load_project};
use rsc_vm::{Value, Vm};
use sha2::{Digest, Sha256};

const BUNDLE_MAGIC: &[u8; 16] = b"RSC_STANDALONE03";
const TRAILER_LEN: u64 = 32 + 8 + 16; // 56 bytes

/// The entry that holds the folder as `rsc build --static` was given it,
/// so `Http.static_file` of that folder reads the bundled copy.
const STATIC_NAME_ENTRY: &str = "static.name";

struct ArchiveEntry {
    rel_path: String,
    data: Vec<u8>,
}

fn encode_archive(entries: &[ArchiveEntry]) -> Vec<u8> {
    let mut out = Vec::new();
    let count = entries.len() as u32;
    out.extend_from_slice(&count.to_le_bytes());
    for e in entries {
        let path_bytes = e.rel_path.as_bytes();
        out.extend_from_slice(&(path_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(path_bytes);
        out.extend_from_slice(&(e.data.len() as u64).to_le_bytes());
        out.extend_from_slice(&e.data);
    }
    out
}

fn decode_archive(bytes: &[u8]) -> Result<Vec<ArchiveEntry>, String> {
    let mut pos = 0usize;
    if bytes.len() < 4 {
        return Err("corrupted standalone archive header".into());
    }
    let count = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
    pos += 4;

    let mut entries = Vec::with_capacity(count);
    for _ in 0..count {
        if pos + 4 > bytes.len() {
            return Err("corrupted archive path length".into());
        }
        let plen = u32::from_le_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        pos += 4;
        if pos + plen + 8 > bytes.len() {
            return Err("corrupted archive entry header".into());
        }
        let rel_path = std::str::from_utf8(&bytes[pos..pos + plen])
            .map_err(|e| format!("invalid UTF-8 path in archive: {e}"))?
            .to_string();
        pos += plen;
        let dlen = u64::from_le_bytes(bytes[pos..pos + 8].try_into().unwrap()) as usize;
        pos += 8;
        if pos + dlen > bytes.len() {
            return Err("truncated archive entry payload".into());
        }
        let data = bytes[pos..pos + dlen].to_vec();
        pos += dlen;
        entries.push(ArchiveEntry { rel_path, data });
    }
    Ok(entries)
}

fn read_clean_host_binary() -> Result<Vec<u8>, String> {
    let exe = env::current_exe()
        .map_err(|e| format!("failed to locate current `rsc` executable: {e}"))?;
    let mut data =
        fs::read(&exe).map_err(|e| format!("failed to read `{}`: {e}", exe.display()))?;

    // If `rsc` itself had a trailer, strip it so nested builds stay clean.
    if data.len() as u64 >= TRAILER_LEN && &data[data.len() - 16..] == BUNDLE_MAGIC {
        let len_offset = data.len() - 24;
        let archive_len =
            u64::from_le_bytes(data[len_offset..len_offset + 8].try_into().unwrap()) as usize;
        let total_tail = archive_len.saturating_add(TRAILER_LEN as usize);
        if total_tail < data.len() {
            data.truncate(data.len() - total_tail);
        }
    }
    Ok(data)
}

fn collect_dir_entries_into(
    base_dir: &Path,
    cur_dir: &Path,
    archive_prefix: &str,
    out: &mut Vec<ArchiveEntry>,
) -> Result<(), String> {
    let mut dir_items: Vec<_> = fs::read_dir(cur_dir)
        .map_err(|e| format!("failed to read `{}`: {e}", cur_dir.display()))?
        .filter_map(|e| e.ok())
        .collect();
    dir_items.sort_by_key(|e| e.path());

    for entry in dir_items {
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || matches!(name, "target" | "node_modules") {
            continue;
        }
        if p.is_dir() {
            collect_dir_entries_into(base_dir, &p, archive_prefix, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(base_dir)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            let data =
                fs::read(&p).map_err(|e| format!("failed to read `{}`: {e}", p.display()))?;
            out.push(ArchiveEntry {
                rel_path: format!("{archive_prefix}/{rel}"),
                data,
            });
        }
    }
    Ok(())
}

/// Collects all transitive pure & prebuilt leaf packages for an `rsc.toml` project into self-contained archive entries.
fn package_rsc_project(
    proj_root: &Path,
    entries: &mut Vec<ArchiveEntry>,
) -> Result<String, String> {
    // First run `load_project` so all diagnostics are checked AND any missing `.so` Leafs are compiled!
    let loaded = load_project(proj_root)?;
    for warning in &loaded.warnings {
        eprintln!("{}", loaded.source_map.render(warning));
    }
    let app_name = loaded.manifest.package.name.clone();

    // Every package the project uses gets a folder of its own under `deps/`,
    // so a bundle keeps the packages and their modules apart as on disk.
    let mut bundle_names: HashMap<PathBuf, String> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    let dependency_dirs = loaded
        .packages
        .iter()
        .flat_map(|package| package.dependencies.iter().map(|(_, dir)| dir));
    for dir in dependency_dirs {
        let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.clone());
        if bundle_names.contains_key(&canonical) {
            continue;
        }
        let base = Manifest::from_dir(dir)
            .map(|manifest| manifest.package.name)
            .unwrap_or_else(|_| "package".to_string());
        let mut name = base.clone();
        let mut copy = 2;
        while !taken.insert(name.clone()) {
            name = format!("{base}_{copy}");
            copy += 1;
        }
        bundle_names.insert(canonical, name);
    }
    let bundle_name = |dir: &Path| {
        let canonical = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        bundle_names.get(&canonical).cloned()
    };
    // The `[dependencies]` of a bundled package: every name it uses, with
    // the folder of that dependency in the bundle (`deps/` is `up` from it).
    let dependencies_toml = |package: &PackageLayout, up: &str| {
        let mut lines: Vec<String> = package
            .dependencies
            .iter()
            .filter_map(|(name, dir)| {
                Some(format!(
                    "{name} = {{ path = \"{up}/{}\" }}\n",
                    bundle_name(dir)?
                ))
            })
            .collect();
        lines.sort();
        if lines.is_empty() {
            String::new()
        } else {
            format!("\n[dependencies]\n{}", lines.concat())
        }
    };

    // Bundle each native leaf into `deps/<name>/`: its `rsc.toml`, its contracts and
    // `prebuilt/<lib_file>`.
    for leaf in &loaded.leafs {
        let lib_file = leaf
            .library_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| format!("invalid library filename `{}`", leaf.library_path.display()))?;
        let lib_bytes = fs::read(&leaf.library_path).map_err(|e| {
            format!(
                "failed to read leaf library `{}`: {e}",
                leaf.library_path.display()
            )
        })?;

        let leaf_dir = leaf.dir.as_path();
        let orig_manifest = Manifest::from_dir(leaf_dir)?;
        let leaf_cfg = orig_manifest.leaf_config();

        let crate_stem = lib_file
            .strip_prefix("lib")
            .unwrap_or(lib_file)
            .split('.')
            .next()
            .unwrap_or(&leaf.package_name);
        let capability = leaf_cfg
            .capability
            .as_ref()
            .map(|capability| format!("capability = \"{capability}\"\n"))
            .unwrap_or_default();
        let returns_res = leaf_cfg
            .returns_result
            .map(|b| format!("returns_result = {b}\n"))
            .unwrap_or_default();

        let leaf_toml = format!(
            "[package]\nname = \"{}\"\nversion = \"{}\"\nkind = \"leaf\"\n\n[leaf]\n{}contract = \"{}\"\ncrate_name = \"{}\"\n{}",
            leaf.package_name,
            orig_manifest.package.version,
            capability,
            leaf_cfg.contract,
            crate_stem,
            returns_res
        );

        let dep_prefix = format!(
            "deps/{}",
            bundle_name(leaf_dir).unwrap_or_else(|| leaf.package_name.clone())
        );
        entries.push(ArchiveEntry {
            rel_path: format!("{dep_prefix}/rsc.toml"),
            data: leaf_toml.into_bytes(),
        });
        // Every contract keeps its place: the root contract and one file per
        // module in the folder next to it.
        for (contract_path, relative) in &leaf.contracts {
            let contract_bytes = fs::read(contract_path).map_err(|e| {
                format!(
                    "failed reading contract `{relative}` of `{}`: {e}",
                    leaf.package_name
                )
            })?;
            entries.push(ArchiveEntry {
                rel_path: format!("{dep_prefix}/{relative}"),
                data: contract_bytes,
            });
        }
        entries.push(ArchiveEntry {
            rel_path: format!("{dep_prefix}/prebuilt/{lib_file}"),
            data: lib_bytes,
        });
    }

    // The `.rsx` files of the project go to `app/src/`, those of each package
    // to `deps/<name>/src/`, each in the folder it has on disk: a folder is a
    // module.
    for (index, package) in loaded.packages.iter().enumerate() {
        let prefix = if index == 0 {
            "app".to_string()
        } else {
            let Some(name) = bundle_name(&package.dir) else {
                continue;
            };
            let manifest = &package.manifest.package;
            entries.push(ArchiveEntry {
                rel_path: format!("deps/{name}/rsc.toml"),
                data: format!(
                    "[package]\nname = \"{}\"\nversion = \"{}\"\nkind = \"pure\"\n{}",
                    manifest.name,
                    manifest.version,
                    dependencies_toml(package, "..")
                )
                .into_bytes(),
            });
            format!("deps/{name}")
        };
        for file_path in &package.files {
            let relative = file_path
                .strip_prefix(&package.source_dir)
                .map_err(|_| format!("`{}` is outside its package", file_path.display()))?
                .to_string_lossy()
                .replace('\\', "/");
            let data = fs::read(file_path)
                .map_err(|e| format!("failed reading `{}`: {e}", file_path.display()))?;
            entries.push(ArchiveEntry {
                rel_path: format!("{prefix}/src/{relative}"),
                data,
            });
        }
    }

    let app_toml = format!(
        "[package]\nname = \"{app_name}\"\nversion = \"{}\"\nkind = \"app\"\n{}",
        loaded.manifest.package.version,
        dependencies_toml(&loaded.packages[0], "../deps")
    );
    entries.push(ArchiveEntry {
        rel_path: "app/rsc.toml".to_string(),
        data: app_toml.into_bytes(),
    });

    Ok(app_name)
}

pub fn cmd_build(
    target: &Path,
    out_opt: Option<&Path>,
    static_dir: Option<&Path>,
    standalone_check: impl Fn(&Path) -> Result<(), String>,
) -> ExitCode {
    let t0 = Instant::now();
    let mut entries: Vec<ArchiveEntry> = Vec::new();

    let default_name = if let Some(proj_root) = find_project_root(target) {
        match package_rsc_project(&proj_root, &mut entries) {
            Ok(name) => name,
            Err(msg) => {
                eprint!("{msg}");
                if !msg.ends_with('\n') {
                    eprintln!();
                }
                return ExitCode::FAILURE;
            }
        }
    } else {
        if let Err(msg) = standalone_check(target) {
            eprint!("{msg}");
            return ExitCode::FAILURE;
        }
        let stem = target
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty() && *s != ".")
            .unwrap_or("app")
            .replace('-', "_");

        if target.is_file() {
            let data = match fs::read(target) {
                Ok(b) => b,
                Err(e) => {
                    eprintln!("error: failed to read `{}`: {e}", target.display());
                    return ExitCode::FAILURE;
                }
            };
            entries.push(ArchiveEntry {
                rel_path: "app/src/main.rsx".to_string(),
                data,
            });
        } else if let Err(e) = collect_dir_entries_into(target, target, "app/src", &mut entries) {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }

        let app_toml =
            format!("[package]\nname = \"{stem}\"\nversion = \"0.1.0\"\nkind = \"app\"\n");
        entries.push(ArchiveEntry {
            rel_path: "app/rsc.toml".to_string(),
            data: app_toml.into_bytes(),
        });
        stem
    };

    if let Some(sdir) = static_dir {
        if !sdir.is_dir() {
            eprintln!(
                "error: `--static` directory `{}` does not exist",
                sdir.display()
            );
            return ExitCode::FAILURE;
        }
        if let Err(e) = collect_dir_entries_into(sdir, sdir, "static", &mut entries) {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
        entries.push(ArchiveEntry {
            rel_path: STATIC_NAME_ENTRY.to_string(),
            data: sdir.to_string_lossy().into_owned().into_bytes(),
        });
    }

    let out_path = out_opt
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from(format!("./{}", default_name.replace('_', "-"))));

    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
        && let Err(e) = fs::create_dir_all(parent)
    {
        eprintln!("error: failed to create `{}`: {e}", parent.display());
        return ExitCode::FAILURE;
    }

    let host_bin = match read_clean_host_binary() {
        Ok(b) => b,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    let archive_bytes = encode_archive(&entries);
    let mut hasher = Sha256::new();
    hasher.update(&archive_bytes);
    let digest: [u8; 32] = hasher.finalize().into();
    let archive_len = archive_bytes.len() as u64;

    let tmp_out = out_path.with_extension("rsc_tmp_build");
    let write_res = (|| -> std::io::Result<()> {
        let mut f = File::create(&tmp_out)?;
        f.write_all(&host_bin)?;
        f.write_all(&archive_bytes)?;
        f.write_all(&digest)?;
        f.write_all(&archive_len.to_le_bytes())?;
        f.write_all(BUNDLE_MAGIC)?;
        f.flush()
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_out);
        eprintln!("error: failed writing `{}`: {e}", out_path.display());
        return ExitCode::FAILURE;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_out, fs::Permissions::from_mode(0o755));
    }

    if let Err(e) = fs::rename(&tmp_out, &out_path) {
        let _ = fs::remove_file(&tmp_out);
        eprintln!("error: failed finalizing `{}`: {e}", out_path.display());
        return ExitCode::FAILURE;
    }

    let total_mb =
        (host_bin.len() + archive_bytes.len() + TRAILER_LEN as usize) as f64 / (1024.0 * 1024.0);
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "ok: built standalone executable `{}` ({total_mb:.2} MB, {} bundled file(s), {elapsed_ms:.1}ms)",
        out_path.display(),
        entries.len()
    );
    ExitCode::SUCCESS
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Checks whether the current executable has a standalone `RSC_STANDALONE03` bundle attached.
/// If so, extracts (once per SHA-256) and executes `main()` or `routes(req)` directly!
pub fn maybe_run_standalone() -> Option<ExitCode> {
    let exe = env::current_exe().ok()?;
    let mut f = File::open(&exe).ok()?;
    let total_len = f.metadata().ok()?.len();
    if total_len < TRAILER_LEN {
        return None;
    }

    f.seek(SeekFrom::End(-(TRAILER_LEN as i64))).ok()?;
    let mut trailer = [0u8; TRAILER_LEN as usize];
    f.read_exact(&mut trailer).ok()?;

    if &trailer[40..56] != BUNDLE_MAGIC {
        return None;
    }

    let sha_bytes = &trailer[0..32];
    let archive_len = u64::from_le_bytes(trailer[32..40].try_into().unwrap());
    if archive_len.saturating_add(TRAILER_LEN) > total_len {
        return None;
    }

    let sha_hex = hex_encode(sha_bytes);
    let cache_base = env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(env::temp_dir)
        .join("rsc-standalone")
        .join(&sha_hex);

    let ready_marker = cache_base.join(".ready");
    if !ready_marker.is_file() {
        let archive_offset = total_len - TRAILER_LEN - archive_len;
        if f.seek(SeekFrom::Start(archive_offset)).is_err() {
            eprintln!("error: failed seeking standalone bundle");
            return Some(ExitCode::FAILURE);
        }
        let mut buf = vec![0u8; archive_len as usize];
        if let Err(e) = f.read_exact(&mut buf) {
            eprintln!("error: failed reading standalone bundle: {e}");
            return Some(ExitCode::FAILURE);
        }
        let entries = match decode_archive(&buf) {
            Ok(es) => es,
            Err(e) => {
                eprintln!("error: {e}");
                return Some(ExitCode::FAILURE);
            }
        };

        let staging = cache_base.with_extension(format!("staging-{}", std::process::id()));
        let _ = fs::remove_dir_all(&staging);
        for entry in entries {
            let out_file = staging.join(&entry.rel_path);
            if let Some(parent) = out_file.parent()
                && let Err(e) = fs::create_dir_all(parent)
            {
                eprintln!("error: failed extracting bundle dir: {e}");
                return Some(ExitCode::FAILURE);
            }
            if let Err(e) = fs::write(&out_file, &entry.data) {
                eprintln!("error: failed extracting `{}`: {e}", entry.rel_path);
                return Some(ExitCode::FAILURE);
            }
        }
        let _ = fs::write(staging.join(".ready"), b"ok");
        if !cache_base.exists() {
            if let Some(p) = cache_base.parent() {
                let _ = fs::create_dir_all(p);
            }
            let _ = fs::rename(&staging, &cache_base);
        }
        let _ = fs::remove_dir_all(&staging);
    }

    Some(execute_extracted_bundle(&cache_base))
}

fn execute_extracted_bundle(bundle_root: &Path) -> ExitCode {
    let app_dir = bundle_root.join("app");
    let proj = match load_project(&app_dir) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("bundle startup error: {e}");
            return ExitCode::FAILURE;
        }
    };

    // CLI / batch entrypoint (`main()`)
    if proj.program.entry_fn.is_some() {
        let db = env::var("RSC_DATABASE_URL").unwrap_or_else(|_| ":memory:".to_string());
        let sql_state = match if db == ":memory:" {
            SqlState::in_memory()
        } else {
            SqlState::open_file(&db)
        } {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        };

        rsc_leafs::env::set_program_args(env::args().skip(1).collect());
        let bundled_static = bundle_root.join("static");
        if bundled_static.is_dir() {
            let name = fs::read_to_string(bundle_root.join(STATIC_NAME_ENTRY)).unwrap_or_default();
            rsc_leafs::fs::set_bundled_static_dir(bundled_static, name);
        }
        let located = proj.source_map.clone();
        rsc_leafs::server::set_error_locator(Arc::new(move |span| located.location(span)));
        let mut vm = proj.new_vm(sql_state);
        return match rsc_vm::on_vm_stack(move || vm.run_main()) {
            Ok(Value::Result { is_ok: false, val }) => {
                eprintln!("runtime error: main() returned Err({})", val.debug_str());
                ExitCode::FAILURE
            }
            Ok(_) => ExitCode::SUCCESS,
            Err(err) if let Some(status) = rsc_diagnostics::exit_status(&err) => {
                ExitCode::from(status)
            }
            Err(err) => {
                eprintln!("runtime error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    // HTTP server entrypoint (`routes(req)`)
    if proj.program.fn_by_name.contains_key("routes") {
        let args: Vec<String> = env::args().skip(1).collect();
        let mut port: u16 = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(3000);
        let bundled_static = bundle_root.join("static");
        let mut static_dir: Option<PathBuf> = bundled_static.is_dir().then_some(bundled_static);
        let mut db_path: Option<String> = None;

        let mut i = 0;
        while i < args.len() {
            match args[i].as_str() {
                "--port" => {
                    if let Some(p) = args.get(i + 1).and_then(|v| v.parse::<u16>().ok()) {
                        port = p;
                    }
                    i += 2;
                }
                "--static" => {
                    if let Some(d) = args.get(i + 1) {
                        static_dir = Some(PathBuf::from(d));
                    }
                    i += 2;
                }
                "--db" => {
                    if let Some(d) = args.get(i + 1) {
                        db_path = Some(d.clone());
                    }
                    i += 2;
                }
                "--tls-cert" | "--tls-key" | "--tls-client-ca" | "--body-limit"
                | "--request-timeout" => i += 2,
                _ => i += 1,
            }
        }

        if let Some(dir) = &static_dir {
            rsc_leafs::fs::set_static_dir(dir.clone());
        }
        let settings = match rsc_leafs::ServerSettings::from_args_and_env(&args) {
            Ok(settings) => settings,
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        };
        let scheme = if settings.tls.is_some() {
            "https"
        } else {
            "http"
        };

        let resolved_db = db_path
            .or_else(|| env::var("RSC_DATABASE_URL").ok())
            .unwrap_or_else(|| "./app.db".to_string());
        let sql_state = match if resolved_db == ":memory:" {
            SqlState::in_memory()
        } else {
            SqlState::open_file(&resolved_db)
        } {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        };

        if proj.program.fn_by_name.contains_key("boot") {
            let mut boot_vm = proj.new_vm(sql_state.clone());
            match rsc_vm::on_vm_stack(move || boot_vm.call_named("boot", &[])) {
                Ok(Value::Result { is_ok: false, val }) => {
                    eprintln!("error: `boot()` returned Err({})", val.debug_str());
                    return ExitCode::FAILURE;
                }
                Err(e) => {
                    eprintln!("error: `boot()` failed: {e}");
                    return ExitCode::FAILURE;
                }
                _ => {}
            }
        }

        let addr = format!("0.0.0.0:{port}");
        let name = proj.manifest.package.name.clone();

        let prog = proj.program.clone();
        let source_map = proj.source_map.clone();
        rsc_leafs::server::set_error_locator(Arc::new(move |span| source_map.location(span)));
        let leafs = Arc::new(Mutex::new(proj.leafs));
        let sql_clone = sql_state.clone();
        let make_vm = Arc::new(move || -> Result<Vm, String> {
            let mut vm = Vm::from_arc(prog.clone());
            attach_std_leafs(&mut vm, sql_clone.clone());
            if let Ok(guard) = leafs.lock() {
                for leaf in guard.iter() {
                    leaf.attach(&mut vm);
                }
            }
            Ok(vm)
        });

        let announce = move |bound: std::net::SocketAddr| {
            println!("{name} listening on {scheme}://{bound} (sqlite: `{resolved_db}`)");
        };
        if let Err(e) = serve_http(&addr, static_dir, make_vm, settings, announce) {
            eprintln!("server error: {e}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    eprintln!("error: bundled app contains neither `main()` nor `routes(req)`");
    ExitCode::FAILURE
}

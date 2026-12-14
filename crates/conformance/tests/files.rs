//! Files and folders through `Fs`: writing, adding to, reading, moving,
//! copying and walking them, what a file tells about itself, and the kind
//! of each error. Every test works in a temporary folder of its own.

use rsc_conformance::{run_source, run_test_source};

fn printed(body: &str) -> String {
    run_source(&format!(
        "use std/fs::{{Fs, Error, ErrorKind}}\nuse std/text\n\nfn main() -> Result<(), Error> !Fs {{\n    let dir = Fs.create_temp_dir()?\n{body}\n    Fs.remove(dir)?\n    Ok(())\n}}\n"
    ))
    .unwrap_or_else(|error| error)
}

#[test]
fn appending_adds_to_the_end_and_creates_a_missing_file() {
    let output = printed(
        r#"    Fs.write_text("${dir}/log.txt", "a\n", true)?
    Fs.write_text("${dir}/log.txt", "b\n", true)?
    Fs.write_bytes("${dir}/log.txt", Bytes.from_utf8("c"), true)?
    println(Fs.read_text("${dir}/log.txt")?)"#,
    );

    assert_eq!(output, "a\nb\nc");
}

#[test]
fn writing_without_append_replaces_the_file() {
    let output = printed(
        r#"    Fs.write_text("${dir}/a.txt", "long text")?
    Fs.write_text("${dir}/a.txt", "short")?
    println(Fs.read_text("${dir}/a.txt")?)"#,
    );

    assert_eq!(output, "short");
}

#[test]
fn metadata_gives_size_kind_and_time_of_change() {
    let output = printed(
        r#"    Fs.write_text("${dir}/a.txt", "héllo")?
    let file = Fs.metadata("${dir}/a.txt")?
    let folder = Fs.metadata(dir)?
    println("${file.size} ${file.is_dir} ${folder.is_dir} ${file.modified.unix() > 1700000000}")"#,
    );

    assert_eq!(output, "6 false true true");
}

#[test]
fn a_missing_path_is_not_found_and_names_the_path() {
    let output = printed(
        r#"    match Fs.metadata("${dir}/gone.txt") {
        Ok(_) => println("found"),
        Err(e) => println("${e.kind == ErrorKind::NotFound} ${e.message.contains("gone.txt")}"),
    }"#,
    );

    assert_eq!(output, "true true");
}

#[test]
fn reading_bytes_that_are_not_utf8_as_text_is_invalid() {
    let output = printed(
        r#"    Fs.write_bytes("${dir}/a.bin", Bytes.from_int(255, 1))?
    match Fs.read_text("${dir}/a.bin") {
        Ok(_) => println("read"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn rename_moves_and_copy_keeps_the_original() {
    let output = printed(
        r#"    Fs.write_text("${dir}/a.txt", "x")?
    Fs.copy("${dir}/a.txt", "${dir}/b.txt")?
    Fs.rename("${dir}/a.txt", "${dir}/c.txt")?
    println("${Fs.list_dir(dir)?} ${Fs.read_text("${dir}/b.txt")?}")"#,
    );

    assert_eq!(output, r#"["b.txt", "c.txt"] x"#);
}

#[test]
fn copying_a_folder_is_invalid() {
    let output = printed(
        r#"    Fs.create_dir_all("${dir}/sub")?
    match Fs.copy("${dir}/sub", "${dir}/other") {
        Ok(_) => println("copied"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn walk_lists_every_path_below_a_folder_sorted() {
    let output = printed(
        r#"    Fs.create_dir_all("${dir}/b/c")?
    Fs.write_text("${dir}/b/c/d.txt", "")?
    Fs.write_text("${dir}/a.txt", "")?
    println("${Fs.walk(dir)?}")"#,
    );

    assert_eq!(output, r#"["a.txt", "b", "b/c", "b/c/d.txt"]"#);
}

#[test]
fn walking_a_missing_folder_is_not_found() {
    let output = printed(
        r#"    match Fs.walk("${dir}/none") {
        Ok(_) => println("walked"),
        Err(e) => println("${e.kind == ErrorKind::NotFound}"),
    }"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn temporary_files_and_folders_are_new_each_time() {
    let output = printed(
        r#"    let first = Fs.create_temp_file()?
    let second = Fs.create_temp_file()?
    let folder = Fs.create_temp_dir()?
    println("${first != second} ${Fs.read_text(first)?.len()} ${Fs.list_dir(folder)?.len()} ${first.starts_with(Fs.temp_dir())}")
    Fs.remove(first)?
    Fs.remove(second)?
    Fs.remove(folder)?"#,
    );

    assert_eq!(output, "true 0 0 true");
}

#[test]
fn a_mocked_fs_answers_metadata_without_a_disk() {
    let output = run_test_source(
        r#"use std/fs::{Fs, Error, FileInfo}

fn size_of(path: String) -> Int !Fs {
    match Fs.metadata(path) {
        Ok(info) => info.size,
        Err(_) => -1,
    }
}

test "size" {
    let size = mock Fs {
        metadata(_p) => Ok(FileInfo { size: 42, modified: DateTime.from_unix(0), is_dir: false }),
    } in { size_of("/nowhere") }
    println("${size}")
}
"#,
    )
    .unwrap_or_else(|error| error);

    assert_eq!(output, "42");
}

#[cfg(unix)]
#[test]
fn temporary_paths_are_for_the_running_user_only() {
    use std::os::unix::fs::PermissionsExt;

    let output = printed(
        r#"    let file = Fs.create_temp_file()?
    let folder = Fs.create_temp_dir()?
    println("${file}\n${folder}")"#,
    );
    let mut paths = output.lines();
    let (file, folder) = (paths.next().unwrap(), paths.next().unwrap());
    let modes = (
        std::fs::metadata(file).unwrap().permissions().mode() & 0o777,
        std::fs::metadata(folder).unwrap().permissions().mode() & 0o777,
    );
    let _ = std::fs::remove_file(file);
    let _ = std::fs::remove_dir(folder);

    assert_eq!(modes, (0o600, 0o700));
}

#[cfg(unix)]
#[test]
fn set_mode_changes_the_permission_bits_metadata_reads() {
    let output = printed(
        r#"    Fs.write_text("${dir}/run.sh", "echo")?
    Fs.set_mode("${dir}/run.sh", Int.parse("750", 8) ?? 0)?
    println(Fs.metadata("${dir}/run.sh")?.mode.to_base(8))"#,
    );

    assert_eq!(output, "750");
}

#[cfg(unix)]
#[test]
fn set_mode_of_a_missing_path_is_not_found() {
    let output = printed(
        r#"    match Fs.set_mode("${dir}/gone", 420) {
        Ok(_) => println("set"),
        Err(e) => println("${e.kind == ErrorKind::NotFound}"),
    }"#,
    );

    assert_eq!(output, "true");
}

#[cfg(unix)]
#[test]
fn a_link_reads_back_its_target_and_reads_through_to_the_file() {
    let output = printed(
        r#"    Fs.write_text("${dir}/real.txt", "data")?
    Fs.link("real.txt", "${dir}/alias.txt")?
    println("${Fs.read_link("${dir}/alias.txt")?} ${Fs.read_text("${dir}/alias.txt")?}")"#,
    );

    assert_eq!(output, "real.txt data");
}

#[cfg(unix)]
#[test]
fn a_link_over_an_existing_path_is_a_conflict() {
    let output = printed(
        r#"    Fs.write_text("${dir}/a.txt", "a")?
    match Fs.link("b.txt", "${dir}/a.txt") {
        Ok(_) => println("linked"),
        Err(e) => println("${e.kind == ErrorKind::Conflict}"),
    }"#,
    );

    assert_eq!(output, "true");
}

#[test]
fn read_link_of_a_plain_file_is_invalid() {
    let output = printed(
        r#"    Fs.write_text("${dir}/a.txt", "a")?
    match Fs.read_link("${dir}/a.txt") {
        Ok(_) => println("link"),
        Err(e) => println("${e.kind == ErrorKind::Invalid}"),
    }"#,
    );

    assert_eq!(output, "true");
}

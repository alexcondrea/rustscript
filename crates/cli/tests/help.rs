//! Asking a command for help prints the usage and does nothing else: no file
//! is formatted, no package is created, no binary is built. A flag `rsc fmt`
//! does not know is an error, not a reason to format the current folder.

use std::{
    fs,
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const LIMIT: Duration = Duration::from_secs(30);

const UNFORMATTED: &str = "use std/http::{Request, Response, Error}\n\npub fn   main(){println(\"x\")}\n\npub fn routes(req: Request) -> Result<Response, Error> {\n    Ok(http::text(req.path))\n}\n";

const COMMANDS: [&str; 12] = [
    "init", "add", "build", "check", "fix", "fmt", "symbols", "run", "test", "dev", "doc", "types",
];

struct Folder {
    dir: PathBuf,
}

impl Folder {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("rsc_help_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("app.rsx"), UNFORMATTED).unwrap();
        Self { dir }
    }

    /// What the command printed and whether it succeeded.
    fn rsc(&self, args: &[&str]) -> (String, bool) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rsc"))
            .args(args)
            .current_dir(&self.dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let started = Instant::now();
        while child.try_wait().unwrap().is_none() {
            if started.elapsed() > LIMIT {
                let _ = child.kill();
                let _ = child.wait();
                panic!("`rsc {}` did not end within {LIMIT:?}", args.join(" "));
            }
            thread::sleep(Duration::from_millis(20));
        }
        let output = child.wait_with_output().unwrap();
        let printed = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        (printed, output.status.success())
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    fn source(&self) -> String {
        fs::read_to_string(self.dir.join("app.rsx")).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn help_after_a_command_prints_the_usage() {
    let folder = Folder::new("usage");
    for command in COMMANDS {
        for flag in ["--help", "-h"] {
            let (printed, succeeded) = folder.rsc(&[command, flag]);
            assert!(
                succeeded && printed.contains("USAGE:"),
                "`rsc {command} {flag}` printed:\n{printed}"
            );
        }
    }
}

#[test]
fn help_after_a_command_leaves_the_folder_as_it_was() {
    let folder = Folder::new("untouched");
    for command in COMMANDS {
        for flag in ["--help", "-h"] {
            folder.rsc(&[command, flag]);
            assert_eq!(
                (folder.entries(), folder.source()),
                (vec!["app.rsx".to_string()], UNFORMATTED.to_string()),
                "after `rsc {command} {flag}`"
            );
        }
    }
}

#[test]
fn fmt_with_an_unknown_flag_is_an_error_that_names_the_flag() {
    let folder = Folder::new("unknown_flag");
    let (printed, succeeded) = folder.rsc(&["fmt", "--chekc"]);
    assert!(
        !succeeded && printed.contains("`--chekc`"),
        "printed:\n{printed}"
    );
}

#[test]
fn fmt_with_an_unknown_flag_formats_nothing() {
    let folder = Folder::new("unknown_flag_untouched");
    folder.rsc(&["fmt", "--chekc"]);
    assert_eq!(folder.source(), UNFORMATTED);
}

#[test]
fn a_program_still_receives_help_as_its_own_argument() {
    let folder = Folder::new("program_argument");
    fs::write(
        folder.dir.join("args.rsx"),
        "use std/env::{Env}\nuse std/list\n\nfn main() !Env {\n    println(Env.args().join(\" \"))\n}\n",
    )
    .unwrap();
    let (printed, succeeded) = folder.rsc(&["run", "args.rsx", "--help"]);
    assert!(
        succeeded && printed.lines().any(|line| line == "--help") && !printed.contains("USAGE:"),
        "printed:\n{printed}"
    );
}

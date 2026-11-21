use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// Writes `contributors.rs` with the repository's `git shortlog -sne HEAD` output as one string
/// constant, for the About page to parse. Without git, outside a clone or in a shallow clone
/// (whose history would undercount) the constant is empty and the page hides the card.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let shortlog = shortlog().unwrap_or_default();
    let out =
        PathBuf::from(env::var("OUT_DIR").expect("cargo sets the output")).join("contributors.rs");
    fs::write(out, format!("const SHORTLOG: &str = {shortlog:?};\n"))
        .expect("cannot write the contributors");
}

fn shortlog() -> Option<String> {
    let git_dir = git(&["rev-parse", "--absolute-git-dir"])?;
    for path in ["HEAD", "refs", "packed-refs"] {
        println!("cargo:rerun-if-changed={}/{path}", git_dir.trim());
    }
    if git(&["rev-parse", "--is-shallow-repository"])?.trim() != "false" {
        return None;
    }
    git(&["shortlog", "-sne", "HEAD"])
}

/// Runs git in the crate's folder and returns its output when it succeeds.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(env::var("CARGO_MANIFEST_DIR").ok()?)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

//! For the release workflow: `pack <unpacker> <program> <version> <setup>`.

#[cfg(windows)]
fn main() {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [unpacker, program, version, setup] = &args[..] else {
        eprintln!("pack <unpacker> <program> <version> <setup>");
        std::process::exit(2);
    };
    let version = version.to_str().unwrap_or_default();
    if let Err(e) = install::pack(unpacker.as_ref(), program.as_ref(), version, setup.as_ref()) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {}

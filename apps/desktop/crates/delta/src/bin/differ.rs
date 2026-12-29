//! For the release: `differ <old> <new> <to>`, two programs or two app folders of a Mac. Writes
//! what changed to `to`, after trying it the way Maple does, and prints its size in bytes.

use std::ffi::OsStr;
use std::{env, fs, io, process};

fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let [old, new, to] = &args[..] else {
        eprintln!("differ <old> <new> <to>");
        process::exit(2);
    };
    match differ(old, new, to) {
        Ok(size) => println!("{size}"),
        Err(error) => {
            eprintln!("{error}");
            process::exit(1);
        }
    }
}

fn differ(old: &OsStr, new: &OsStr, to: &OsStr) -> io::Result<usize> {
    let read = |path: &OsStr| match fs::metadata(path)?.is_dir() {
        true => delta::pack(path.as_ref()),
        false => fs::read(path),
    };
    let old = read(old)?;
    let difference = delta::make(&old, &read(new)?)?;
    delta::apply(&old, &difference[..], io::sink())?;
    fs::write(to, &difference)?;
    Ok(difference.len())
}

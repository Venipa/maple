//! `Maple-Setup.exe`: the small unpacker around the packed program. It knows nothing about installing: the program does that
//! itself (crates/install, crates/maple/src/setup.rs).
//!
//! Started by hand it unpacks the program into a folder of its own under TEMP, lets it show the window of the setup, and
//! clears up behind it. With `--quiet [--all] [--dir=<folder>]`, or the words Inno Setup had for it, it unpacks straight
//! into the place where Maple is to stay and lets it settle there. The program carries a copy of it without a packed
//! program, which takes the last files away behind a removal (`--sweep`).
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod files;
#[cfg(windows)]
mod inno;
#[cfg(windows)]
mod paint;
#[cfg(windows)]
mod text;
#[cfg(windows)]
mod window;

#[cfg(windows)]
use install::{code, command::Unpacker as Asked, rights};

#[cfg(windows)]
fn main() {
    use windows_sys::Win32::System::LibraryLoader::{
        LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
    };
    // SAFETY: nothing to it. What is loaded later comes from Windows' own folder, as what was loaded at the start.
    unsafe { SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32) };
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    std::process::exit(run(&args));
}

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn run(args: &[std::ffi::OsString]) -> i32 {
    let (asked, reopen) = match inno::read(args) {
        Some(said) => {
            // Before anything with other rights is started: only this process is the child of that Maple.
            inno::wait_for_starter();
            said
        }
        None => (Asked::read(args), false),
    };
    if lowered(&asked, rights::raised()) {
        return rights::as_the_user();
    }
    match asked {
        Asked::Bad => code::FAILED,
        Asked::Sweep { pid, files } => {
            files::sweep(pid, &files);
            code::DONE
        }
        Asked::Window => window::run(),
        Asked::Quiet { all, .. } if reopen => {
            let said = again(&asked);
            // Whatever came of it, the listener gets a Maple back. One that is open needs no second one.
            if said != code::OPEN {
                inno::reopen(all);
            }
            said
        }
        Asked::Quiet { all: true, .. } if !rights::elevated() => again(&asked),
        Asked::Quiet { all, dir } => {
            // Also here, or the sweeper of an earlier removal outlives it. Not with an administrator's rights.
            if !all {
                files::tidy(&std::env::temp_dir());
            }
            files::quiet(all, dir)
        }
    }
}

/// This program once more with these words, as administrator where it needs one; its exit code. The mark that a setup is
/// at work ends with that process, and Maple does not start before.
#[cfg(windows)]
fn again(asked: &Asked) -> i32 {
    if matches!(asked, Asked::Quiet { all: true, .. }) && !rights::elevated() {
        return rights::as_administrator(&install::command::line(&asked.words()));
    }
    std::env::current_exe()
        .and_then(|me| files::unseen(me).args(asked.words()).status())
        .ok()
        .and_then(|status| status.code())
        .unwrap_or(code::FAILED)
}

/// A program that others can write to must never run as administrator: what an administrator started for one user goes on
/// without those rights. So does the sweeper, which deletes whatever it is told and is never started with them by us.
#[cfg(windows)]
fn lowered(asked: &Asked, raised: bool) -> bool {
    raised
        && matches!(
            asked,
            Asked::Window | Asked::Quiet { all: false, .. } | Asked::Sweep { .. }
        )
}

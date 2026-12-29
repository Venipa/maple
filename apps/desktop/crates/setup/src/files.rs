//! What the unpacker does with files: the quiet way, its folders under TEMP, and the sweeping behind a removal.

use std::{
    collections::hash_map::RandomState,
    ffi::OsStr,
    fs,
    hash::BuildHasher as _,
    io,
    os::windows::{ffi::OsStrExt as _, process::CommandExt as _},
    path::{Component, Path, PathBuf, Prefix},
    process::Command,
    thread::sleep,
    time::Duration,
};

use install::{APP, Packed, code, settle};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Storage::FileSystem::GetDriveTypeW,
    System::Threading::{
        CREATE_NO_WINDOW, INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    },
};

/// To start `program` without a console window, whatever it is.
pub fn unseen(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    command
}

/// A whole path on a drive of this PC.
fn local(folder: &Path) -> bool {
    let mut parts = folder.components();
    let Some(Component::Prefix(prefix)) = parts.next() else {
        return false;
    };
    let Prefix::Disk(letter) = prefix.kind() else {
        return false;
    };
    const REMOTE: u32 = 4;
    let root: Vec<u16> = OsStr::new(&format!("{}:\\", letter as char))
        .encode_wide()
        .chain([0])
        .collect();
    // SAFETY: the path ends with NUL.
    matches!(parts.next(), Some(Component::RootDir))
        && unsafe { GetDriveTypeW(root.as_ptr()) } != REMOTE
}

/// `--quiet`: straight into the place where Maple stays, and it settles there.
pub fn quiet(all: bool, dir: Option<PathBuf>) -> i32 {
    if dir.as_deref().is_some_and(|d| !local(d)) || !install::at_work() {
        return code::FAILED;
    }
    let folder = dir.unwrap_or_else(|| install::installed::folder(all));
    settle::bring(all, &folder, |to| Packed::mine()?.unpack(to, &mut |_| true))
}

/// A scanner may hold a file for a while.
fn remove(file: &Path) {
    for _ in 0..50 {
        match fs::remove_file(file) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => sleep(Duration::from_millis(100)),
            _ => return,
        }
    }
}

/// How the names of our folders under TEMP begin.
fn folder_prefix() -> String {
    format!("{}-setup-", APP.id)
}

/// A new folder under `temp` for the program, with a name nobody can know before.
pub fn fresh(temp: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(temp)?;
    loop {
        let random = RandomState::new().hash_one(std::process::id()) as u32;
        let folder = temp.join(format!("{}{random:08x}", folder_prefix()));
        match fs::create_dir(&folder) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
            done => return done.map(|()| folder),
        }
    }
}

/// Folders that earlier runs left behind: only ours by their name, only our file in them, and only if then empty. One that
/// is in use stays, as its file cannot be deleted.
pub fn tidy(temp: &Path) {
    let start = folder_prefix();
    for entry in fs::read_dir(temp).into_iter().flatten().flatten() {
        let name = entry.file_name();
        // The sweeper of an earlier removal, which could not delete itself. One that runs stays.
        if name.to_str().is_some_and(|n| APP.is_sweeper(n))
            && entry.file_type().is_ok_and(|t| t.is_file())
        {
            let _ = fs::remove_file(entry.path());
        }
        let ours = name
            .to_str()
            .and_then(|n| n.strip_prefix(&start))
            .is_some_and(|hex| hex.len() == 8 && hex.bytes().all(|b| b.is_ascii_hexdigit()));
        let folder = entry.path();
        if ours && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = fs::remove_file(folder.join(APP.exe));
            let _ = fs::remove_dir(&folder);
        }
    }
}

/// The folder of this run: the program in it, then itself. The program may still be held for a moment.
pub fn clear(folder: &Path) {
    remove(&folder.join(APP.exe));
    let _ = fs::remove_dir(folder);
}

/// `--sweep`: once that process has ended, these files and then their folders, if empty. Nothing else, ever. It has the
/// rights of the user who named them, so it goes wherever the folder of the program was written through.
pub fn sweep(pid: u32, files: &[PathBuf]) {
    // SAFETY: a handle of our own, closed once. None: the process has ended, or cannot be waited for, and then its file
    // cannot be deleted while it runs.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            WaitForSingleObject(process, INFINITE);
            CloseHandle(process);
        }
    }
    // The last one says that the folder is ours: it goes only once all before it are gone.
    let (last, first) = match files.split_last() {
        Some((last, first)) => (Some(last), first),
        None => (None, files),
    };
    let gone = |f: &Path| {
        fs::remove_file(f).map_or_else(
            |e| e.kind() == io::ErrorKind::NotFound || !f.is_file(),
            |()| true,
        )
    };
    for _ in 0..300 {
        // Each is tried in every round, in the order given.
        let left = first.iter().filter(|f| !gone(f)).count();
        if left == 0 && last.is_none_or(|f| gone(f)) {
            break;
        }
        sleep(Duration::from_millis(100));
    }
    // A folder that is a link stays: removing it would take the link away with all it shows still there. One above
    // is the user's own business: a profile moved to another drive.
    for folder in files.iter().filter_map(|f| f.parent()) {
        if fs::symlink_metadata(folder).is_ok_and(|m| m.is_dir()) {
            let _ = fs::remove_dir(folder);
        }
    }
}

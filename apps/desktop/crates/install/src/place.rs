//! One program file takes the place of another one that runs, in one step: there is a Maple at every moment. The old one
//! stays as a spare until the new one has opened its window.
//!
//! What an administrator's process may trust. A Maple for everyone stays in the folder it was set up into, which can be one
//! where every user may write (`D:\Program Files\Maple` takes the rights of `D:\`). There a file can change between the moment
//! it is checked and the moment it is started, so a program from such a folder never proves anything to a process with more
//! rights, and never gets them from one:
//! - What is new is first written into [`staging`], a folder only administrators can write to, and checked there: against the
//!   signed list for an update, or it comes out of the setup that runs. Only that copy is started with the rights.
//! - It copies itself into the real folder. Whoever changes it there gains nothing they did not have: from then on it only
//!   ever runs with the rights of the user who opens it.
//! - Where the folder is comes from the entry of all users, which only administrators write. Nothing is written through a
//!   link in the path, which would lead the writing to another place.
//! - The one start with more rights that has to come from the folder itself, taking Maple off or back, is asked of the user by
//!   Windows, and the file is held against any change until it runs (`rights::run_as_administrator`).

use crate::{APP, installed::known, wide};
use std::{
    fs, io,
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    path::{Component, Path, PathBuf},
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_SHARE_READ, GetFileInformationByHandle,
        MOVEFILE_DELAY_UNTIL_REBOOT, MoveFileExW,
    },
    UI::Shell::{FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86},
};

/// How long a file that somebody holds (a scanner, somebody reads it) is tried again.
const HELD: Duration = Duration::from_secs(3);

/// The new one, beside `exe`, before it takes its place.
pub fn new_of(exe: &Path) -> PathBuf {
    exe.with_file_name(APP.coming)
}

/// The spare of `version`, beside `exe`.
pub fn spare_of(exe: &Path, version: &str) -> PathBuf {
    exe.with_file_name(APP.spare(version))
}

/// Held while this process has a half file beside the program: `tidy` waits.
pub fn files() -> MutexGuard<'static, ()> {
    static FILES: Mutex<()> = Mutex::new(());
    FILES.lock().unwrap_or_else(|e| e.into_inner())
}

/// The coming one becomes `exe`. `there`: the version that has that name now and stays as its spare; none: nothing is there.
/// If it fails, everything is as before.
pub fn put(exe: &Path, there: Option<&str>) -> io::Result<()> {
    swap(&new_of(exe), exe, there).map(drop)
}

/// The spare has the name again, the one that had it is gone.
pub fn back(exe: &Path, spare: &Path) -> io::Result<()> {
    // The one that goes may run too: it gets a second name for the moment, as in `put`.
    if let Some(gone) = swap(spare, exe, exe.is_file().then_some("0"))? {
        let _ = fs::remove_file(gone);
    }
    Ok(())
}

/// `put` with any file as the coming one. Gives back the name of the spare.
pub fn swap(coming: &Path, exe: &Path, there: Option<&str>) -> io::Result<Option<PathBuf>> {
    let missing = |file: &Path| match file.is_file() {
        true => Ok(()),
        false => Err(io::Error::from(io::ErrorKind::NotFound)),
    };
    missing(coming)?;
    let Some(version) = there else {
        if exe.exists() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        again(|| fs::rename(coming, exe))?;
        return Ok(None);
    };
    // Before a leftover spare goes: without `exe` it may be the only copy.
    missing(exe)?;
    let (spare, ready) = free(exe, version)?;
    let mut moved = false;
    if !ready {
        match again(|| fs::hard_link(exe, &spare)) {
            Ok(()) => {}
            // ERROR_INVALID_FUNCTION and ERROR_NOT_SUPPORTED: the disk knows no hard links (exFAT).
            // shortcut: a power cut between the two renames leaves no program there, the setup repairs it.
            Err(e) if matches!(e.raw_os_error(), Some(1 | 50)) => {
                again(|| fs::rename(exe, &spare))?;
                moved = true;
            }
            Err(e) => return Err(e),
        }
    }
    // One step also over a running program: Rust renames with POSIX semantics when Windows says no.
    if let Err(e) = again(|| fs::rename(coming, exe)) {
        if moved {
            let _ = again(|| fs::rename(&spare, exe));
        } else if !ready {
            let _ = fs::remove_file(&spare);
        }
        return Err(e);
    }
    Ok(Some(spare))
}

/// A name for the spare of `version`, and whether it is one already.
fn free(exe: &Path, version: &str) -> io::Result<(PathBuf, bool)> {
    let mut last = io::ErrorKind::AlreadyExists.into();
    for n in 1..10 {
        let spare = match n {
            1 => spare_of(exe, version),
            _ => spare_of(exe, &format!("{version}.{n}")),
        };
        match fs::remove_file(&spare) {
            Ok(()) => return Ok((spare, false)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((spare, false)),
            // Somebody runs it.
            Err(_) if id(&spare).is_some_and(|i| Some(i) == id(exe)) => return Ok((spare, true)),
            Err(e) => last = e,
        }
    }
    Err(last)
}

fn again(mut step: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let end = Instant::now() + HELD;
    loop {
        match step() {
            // ERROR_ACCESS_DENIED and ERROR_SHARING_VIOLATION.
            Err(e) if matches!(e.raw_os_error(), Some(5 | 32)) && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

/// What tells one file from another, whatever name it has: volume and file index.
pub fn id(file: &Path) -> Option<[u32; 3]> {
    let file = fs::File::open(file).ok()?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the handle is open, and Windows fills in the whole struct.
    let done = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
    (done != 0).then_some([
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ])
}

/// The files beside `exe`, by name.
fn beside(exe: &Path) -> impl Iterator<Item = (PathBuf, String)> {
    let folder = exe.parent().and_then(|f| fs::read_dir(f).ok());
    folder
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| Some((f.path(), f.file_name().into_string().ok()?)))
}

/// The spare that is the file `of`.
pub fn spare_with(exe: &Path, of: [u32; 3]) -> Option<PathBuf> {
    beside(exe)
        .find(|(path, name)| APP.is_spare(name) && id(path) == Some(of))
        .map(|(path, _)| path)
}

/// Takes away spares and halves beside `exe` that nobody runs.
pub fn tidy(exe: &Path) {
    // Without the program they may be all there is.
    if !exe.is_file() {
        return;
    }
    for (path, name) in beside(exe) {
        if name == APP.coming || name == APP.copy || APP.is_spare(&name) {
            // Windows refuses the one that runs.
            let _ = fs::remove_file(path);
        }
    }
}

/// Opens `file` so that nobody can write, rename or delete it for as long as this lives. Everybody may read and start it.
pub fn held(file: &Path) -> io::Result<fs::File> {
    fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(file)
}

/// Whether `folder` lies below one of the folders of Windows for programs, where only administrators write.
pub fn guarded(folder: &Path) -> bool {
    let up = folder.components().any(|c| c == Component::ParentDir);
    let folder = plain(folder);
    !up && [&FOLDERID_ProgramFiles, &FOLDERID_ProgramFilesX86]
        .into_iter()
        .map(|id| plain(&known(id)))
        .any(|programs| !programs.as_os_str().is_empty() && folder.starts_with(programs))
}

/// Where a new program for everyone is written and checked before it goes into `folder`: the folder itself where only
/// administrators write, else one beside it under Program Files.
pub fn staging(folder: &Path) -> PathBuf {
    match guarded(folder) {
        true => folder.to_owned(),
        false => known(&FOLDERID_ProgramFiles).join(format!("{}.setup", APP.name)),
    }
}

/// Windows paths do not care about case, nor about a backslash at the end.
pub fn same(a: &Path, b: &Path) -> bool {
    plain(a) == plain(b)
}

fn plain(path: &Path) -> PathBuf {
    let path: PathBuf = path.components().collect();
    path.to_string_lossy().to_lowercase().into()
}

/// The path as the disk has it, without short names and links. One that is not there stays as it is.
pub(crate) fn full(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// A link or a junction.
pub(crate) fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// Whether this process can make a file there.
pub fn writable(folder: &Path) -> bool {
    let probe = folder.join("maple-setup.probe");
    let made = fs::File::create_new(&probe).is_ok();
    if made {
        let _ = fs::remove_file(probe);
    }
    made
}

/// Marks a file or an empty folder to go at the next restart. Needs an administrator.
pub fn at_restart(path: &Path) -> io::Result<()> {
    let path = wide(path);
    // SAFETY: the name ends with NUL; no new name means: delete it.
    match unsafe { MoveFileExW(path.as_ptr(), std::ptr::null(), MOVEFILE_DELAY_UNTIL_REBOOT) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

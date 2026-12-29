//! Taking Maple off the PC: what the setup wrote, and nothing more. The entry in the list of programs goes last, so that a
//! removal that was cut off can be done again.

use crate::{
    APP, at_work, close, code,
    command::{Program, Unpacker, line},
    installed::UNINSTALL,
    opening::command,
    place::{self, is_link, same},
    rights,
    settle::{Pc, TEXTS, associations_changed, class_of, endings, link_name, root},
    shortcut,
};
use std::{
    collections::hash_map::RandomState,
    fs,
    hash::BuildHasher,
    io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// How long data is tried again that somebody still holds: the web view of a Maple that was just closed lets go a moment
/// after it.
const PATIENCE: Duration = Duration::from_secs(5);

/// Why Maple did not go, or not all of it.
#[derive(Debug)]
pub enum Trouble {
    /// Maple is open. `others`: only for somebody else who is signed in.
    Open {
        others: bool,
    },
    /// Windows was not allowed to go on as administrator: nothing changed.
    NotAllowed,
    /// Another setup or removal is at work.
    AtWork,
    /// This program is not one that is set up.
    NotSetUp,
    /// A build without the sweeper: it cannot take its own file away. Nothing changed.
    NoSweeper,
    /// Maple is off, but these stayed.
    Left(Vec<PathBuf>),
    Io(io::Error),
}

/// Whether this program is set up for everyone.
pub fn for_everyone(pc: &Pc) -> bool {
    pc.names_folder(true, pc.folder())
}

/// Takes this program off the PC, for everyone by a second one with the rights of an administrator. `data`: the user's own
/// folders of Maple that go too; none are taken where it is set up for everyone, for they are other people's.
/// `sweeper`: the unpacker, which takes the last files away once this program has ended, as it cannot delete itself. Empty
/// in a build that was not packed.
pub fn run(pc: &Pc, data: &[PathBuf], sweeper: &[u8]) -> Result<(), Trouble> {
    let all = for_everyone(pc);
    if !all || rights::elevated() {
        return uninstall(pc, all, if all { &[] } else { data }, sweeper);
    }
    let others = || !close::runs_here(pc.folder());
    if pc.open(true, pc.folder()) {
        return Err(Trouble::Open { others: others() });
    }
    let words = line(&Program::Remove { quiet: true }.words());
    match rights::run_as_administrator(&pc.exe, &words, || {}) {
        Ok(code::DONE) => {
            // The administrator may be another person: this user's own shortcut is ours to clear.
            unlink(&pc.desktop[0], &pc.exe).map_err(Trouble::Io)
        }
        Ok(code::OPEN) => Err(Trouble::Open { others: others() }),
        Ok(code::NOT_ALLOWED) => Err(Trouble::NotAllowed),
        Ok(code) => Err(Trouble::Io(io::Error::other(format!(
            "the administrator's part ended with {code}"
        )))),
        Err(e) => Err(Trouble::Io(e)),
    }
}

fn uninstall(pc: &Pc, all: bool, data: &[PathBuf], sweeper: &[u8]) -> Result<(), Trouble> {
    let folder = pc.folder();
    if !pc.names_folder(all, folder) {
        return Err(Trouble::NotSetUp);
    }
    if !all && sweeper.is_empty() {
        return Err(Trouble::NoSweeper);
    }
    // A copy that somebody runs from another folder has the same data.
    if pc.open(all, folder) || (!data.is_empty() && close::runs()) {
        return Err(Trouble::Open {
            others: all && !close::runs_here(folder),
        });
    }
    if !at_work() {
        return Err(Trouble::AtWork);
    }
    let end = Instant::now() + PATIENCE;
    let left = loop {
        let mut left = vec![];
        for dir in data {
            delete_folder(dir, folder, &mut left);
        }
        if left.is_empty() || Instant::now() >= end {
            break left;
        }
        std::thread::sleep(Duration::from_millis(250));
    };
    untell(pc, all)
        .and_then(|()| files(folder, all, sweeper))
        .and_then(|()| unlist(all))
        .map_err(Trouble::Io)?;
    match left.is_empty() {
        true => Ok(()),
        false => Err(Trouble::Left(left)),
    }
}

/// What the setup wrote for Windows, but for the entry in the list of programs.
fn untell(pc: &Pc, all: bool) -> io::Result<()> {
    let root = root(all);
    for ending in endings() {
        let dot = format!(r"Software\Classes\.{ending}");
        let with = format!(r"{dot}\OpenWithProgids");
        root.delete(&class_of(ending))?;
        root.delete_value(&with, &format!("{}.{ending}", APP.class))?;
        // Where only Maple knew the type, as Inno did.
        root.delete_empty(&with);
        root.delete_empty(&dot);
    }
    root.delete(&format!(r"Software\Classes\Applications\{}", APP.exe))?;
    root.delete(&format!(r"Software\Classes\{}", APP.id))?;
    root.delete_value(r"Software\RegisteredApplications", APP.name)?;
    root.delete(&format!(r"Software\{}\Capabilities", APP.class))?;
    root.delete_empty(&format!(r"Software\{}", APP.class));
    let program = pc.folder().join(APP.exe);
    for place in [&pc.menu, &pc.desktop] {
        unlink(&place[usize::from(all)], &program)?;
    }
    associations_changed();
    Ok(())
}

/// Takes our shortcut away from `place`, if it starts this very program.
fn unlink(place: &Path, program: &Path) -> io::Result<()> {
    let link = place.join(link_name());
    match shortcut::target(&link).is_some_and(|to| same(&to, program)) {
        true => fs::remove_file(link),
        false => Ok(()),
    }
}

/// While the entry is there, the removal can be done again.
fn unlist(all: bool) -> io::Result<()> {
    [APP.inno, APP.name]
        .into_iter()
        .try_for_each(|id| root(all).delete(&format!(r"{UNINSTALL}\{id}")))
}

/// Whether the setup or an update put a file of this name beside the program.
fn of_program(name: &str) -> bool {
    [APP.exe, APP.coming, APP.copy].contains(&name)
        || TEXTS.iter().any(|(text, _)| *text == name)
        || APP.is_spare(name)
}

/// The files of the program, by name. What cannot go now goes with the restart, or by the sweeper once this program has
/// ended.
fn files(folder: &Path, all: bool, sweeper: &[u8]) -> io::Result<()> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)?
        .flatten()
        .filter(|e| e.file_name().to_str().is_some_and(of_program))
        .map(|e| e.path())
        .filter(|f| f.is_file())
        .collect();
    // The program itself last: as long as it is there, so is what to start.
    files.sort_by_key(|f| f.ends_with(APP.exe));
    let random = || RandomState::new().hash_one(std::process::id()) as u32;
    if all {
        for file in files {
            if fs::remove_file(&file).is_err() {
                // It runs: out of the way under a new name, for a setup that comes before the restart. Never marked under
                // its own name: the restart would take the file of that setup.
                let away = file.with_file_name(format!("removed-{:08x}.exe", random()));
                if fs::rename(&file, &away).is_ok() {
                    place::at_restart(&away)?;
                }
            }
        }
        if fs::remove_dir(folder).is_err() {
            // Goes only if it is empty by then.
            place::at_restart(folder)?;
        }
        return Ok(());
    }
    let program = std::env::temp_dir().join(APP.sweeper(random()));
    io::Write::write_all(&mut fs::File::create_new(&program)?, sweeper)?;
    let sweep = Unpacker::Sweep {
        pid: std::process::id(),
        files,
    };
    command(&program).args(sweep.words()).spawn().map(drop)
}

/// Every file in the folder and below, and each folder once it is empty. A link or a junction stays, with all that it
/// leads to, and so does the program, if somebody set it up in here (`keep`). What could not be deleted goes into `left`.
fn delete_folder(dir: &Path, keep: &Path, left: &mut Vec<PathBuf>) {
    if is_link(dir) {
        return left.push(dir.into());
    }
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return,
        Err(_) => return left.push(dir.into()),
    };
    let before = left.len();
    let program = same(keep, dir);
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(t) if t.is_symlink() => left.push(path),
            Ok(t) if t.is_dir() => delete_folder(&path, keep, left),
            _ if program && entry.file_name().to_str().is_some_and(of_program) => {}
            _ => match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => left.push(path),
                _ => {}
            },
        }
    }
    // One that is not empty holds what was kept, or what is named already.
    let empty = || fs::read_dir(dir).is_ok_and(|mut d| d.next().is_none());
    if fs::remove_dir(dir).is_err() && left.len() == before && empty() {
        left.push(dir.into());
    }
}

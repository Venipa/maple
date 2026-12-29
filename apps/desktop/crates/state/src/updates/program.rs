//! Windows: a new Maple in the place of the one that runs.

use std::fs::File;
use std::io::{Read as _, Write as _};
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result};
use install::command::{Program, line};
use install::{Packed, code, place, settle, watch};

use super::install::{Install, TARGET, discard};
use super::list::Listed;
use super::{PUBLIC_KEY, SIGNATURE, SUMS, ordered, version};

/// Larger than any program or list of ours, so an administrator's part never reads without end.
const LARGEST: u64 = 300 * 1024 * 1024;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// The program of `version` as a release carries it, which differences are made from.
fn name_of(version: &str) -> String {
    format!("maple-v{version}-{TARGET}.exe")
}

/// Whether `offered` is newer than the running version, whatever channel it is from.
fn newer(offered: &str) -> bool {
    ordered(offered) > ordered(version())
}

/// Takes the program of `offered` out of the downloaded `setup`, which goes, and returns where it
/// lies. An install for everyone never goes back to an older version, see [`apply`], and hears so
/// before Windows asks for an administrator.
pub(super) fn unpack(
    setup: &Path,
    offered: &str,
    everyone: bool,
    listed: &Listed,
) -> Result<PathBuf> {
    anyhow::ensure!(
        !everyone || newer(offered),
        "an install for everyone takes no older version"
    );
    let name = name_of(offered);
    let program = setup.with_file_name(&name);
    discard(&program);
    let unpacked = Packed::of(setup).and_then(|packed| packed.unpack(&program, &mut |_| true));
    discard(setup);
    unpacked.map_err(|fault| anyhow::anyhow!("cannot unpack the new version: {fault}"))?;
    checked(program, &name, listed)
}

/// Makes the program of `offered` out of the one at `exe` and the downloaded `difference`, which
/// goes, and returns where it lies.
pub(super) fn patch(
    difference: &Path,
    offered: &str,
    exe: &Path,
    listed: &Listed,
) -> Result<PathBuf> {
    let name = name_of(offered);
    let program = difference.with_file_name(&name);
    let made = make(exe, difference, &program);
    discard(difference);
    if made.is_err() {
        discard(&program);
    }
    made?;
    checked(program, &name, listed)
}

fn make(exe: &Path, difference: &Path, program: &Path) -> Result<()> {
    let old = std::fs::read(exe).context("cannot read the running version")?;
    let difference = File::open(difference).context("cannot open the difference")?;
    let new = File::create(program).context("cannot keep the new version")?;
    delta::apply(&old, difference, new).context("cannot apply the difference")
}

/// Gives `program` back when it is the one the signed list names, and deletes it otherwise.
fn checked(program: PathBuf, name: &str, listed: &Listed) -> Result<PathBuf> {
    let checked = read(&program).and_then(|bytes| listed.matches(name, &bytes));
    if checked.is_err() {
        discard(&program);
    }
    checked.map(|()| program)
}

/// The whole of a plain file. Refuses a link: an administrator's part reads from a folder of the
/// user, who could point one anywhere.
fn read(path: &Path) -> Result<Vec<u8>> {
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;

    let file = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .with_context(|| format!("cannot open {}", path.display()))?;
    let kind = file.metadata().context("cannot look at the update")?;
    anyhow::ensure!(
        kind.is_file() && kind.len() <= LARGEST,
        "{} is no plain file of ours",
        path.display()
    );
    let mut bytes = Vec::with_capacity(kind.len() as usize);
    file.take(LARGEST)
        .read_to_end(&mut bytes)
        .context("cannot read the update")?;
    Ok(bytes)
}

/// Puts what [`Install::prepare`] readied in the place of the running program at `exe`, for
/// everyone through an administrator, and leaves starting it to the version that was there. The
/// caller ends this process right after. `mine` is the file this process runs from.
pub(super) fn swap(prepared: &Path, exe: &Path, everyone: bool, mine: [u32; 3]) -> Result<()> {
    anyhow::ensure!(!install::being_installed(), "a setup is at work");
    // Another user's Maple may have put a new version in already, which only has to be started.
    if place::id(exe) == Some(mine) {
        let folder = prepared.parent().context("the update has no folder")?;
        match everyone {
            true => apply_elevated(exe, folder)?,
            false => {
                put(&waiting(folder, &signed(folder)?)?, exe)?;
            }
        }
    }
    let spare = place::spare_with(exe, mine).context("the running version has no spare")?;
    let watching = Command::new(&spare)
        .args(Program::Watch(std::process::id()).words())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
    if let Err(error) = watching {
        if !everyone && let Err(error) = place::back(exe, &spare) {
            log::warn!("updates: the running version cannot take its place back: {error}");
        }
        return Err(error).context("cannot start the watcher");
    }
    Ok(())
}

/// Has the installed program put the update in `folder` in place as administrator, see [`apply`].
fn apply_elevated(exe: &Path, folder: &Path) -> Result<()> {
    let words = line(&Program::Apply(folder.to_path_buf()).words());
    match watch::elevated(exe, &words) {
        Some(code::DONE) => Ok(()),
        Some(code) => anyhow::bail!("the administrator's part ended with {code}"),
        None => anyhow::bail!("windows was not allowed to go on as administrator"),
    }
}

/// The list beside a readied program, with its signature checked once more.
fn signed(folder: &Path) -> Result<Listed> {
    let key = PUBLIC_KEY.context("this build has no key to check updates with")?;
    Listed::check(
        read(&folder.join(SUMS))?,
        &read(&folder.join(SIGNATURE))?,
        key,
    )
}

/// The program `listed` names, out of `folder`. Only these bytes go on from here, so whatever
/// happens to the folder after the check changes nothing.
fn waiting(folder: &Path, listed: &Listed) -> Result<Vec<u8>> {
    let name = name_of(
        listed
            .version(TARGET)
            .context("the release lists no program")?,
    );
    let program = read(&folder.join(&name))?;
    listed.matches(&name, &program)?;
    Ok(program)
}

/// Puts `program` in the place of `exe` and returns the name the version before has now. After a
/// failure everything is as it was.
fn put(program: &[u8], exe: &Path) -> Result<PathBuf> {
    let _files = place::files();
    let coming = place::new_of(exe);
    discard(&coming);
    let put = lay(&coming, program).and_then(|()| {
        place::swap(&coming, exe, Some(version()))
            .context("cannot put the new version in place")?
            .context("there was no version before")
    });
    if put.is_err() {
        discard(&coming);
    }
    put
}

/// Writes `program` to `path` and waits until the disk has it.
fn lay(path: &Path, program: &[u8]) -> Result<()> {
    let mut file = File::create_new(path).context("cannot write beside the running version")?;
    file.write_all(program)
        .and_then(|()| file.sync_all())
        .context("cannot write the new version")
}

/// As administrator, for an install for everyone: puts the update that lies in `folder` in the
/// place of this program and tells Windows. Trusts nothing in that folder but the signed list, and
/// never takes an older version that was signed once. Returns the exit code.
pub(super) fn apply(folder: &Path) -> i32 {
    match apply_here(folder) {
        Ok(()) => code::DONE,
        Err(error) => {
            log::error!("updates: cannot put the update in place for everyone: {error:#}");
            code::FAILED
        }
    }
}

fn apply_here(folder: &Path) -> Result<()> {
    let Install::Setup {
        exe,
        everyone: true,
        ..
    } = Install::current()
    else {
        anyhow::bail!("this copy is not installed for everyone");
    };
    anyhow::ensure!(install::at_work(), "a setup is at work");
    let listed = signed(folder)?;
    anyhow::ensure!(
        listed.version(TARGET).is_some_and(newer),
        "the update is not newer"
    );
    let new = waiting(folder, &listed)?;
    let old = std::fs::read(exe).context("cannot read the running version")?;
    let spare = put(&new, exe)?;
    if !settle::tell_for_everyone(exe, &new) {
        place::back(exe, &spare).context("the version before cannot take its place back")?;
        // The list of programs may name the new one by now.
        settle::tell_for_everyone(exe, &old);
        anyhow::bail!("the new version cannot tell windows about itself");
    }
    // Nobody but an administrator can delete it later.
    if let Err(error) = place::at_restart(&spare) {
        log::warn!("updates: the version before stays: {error}");
    }
    Ok(())
}

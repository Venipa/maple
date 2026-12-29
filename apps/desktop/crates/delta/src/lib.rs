//! What changed from one version of Maple to the next, for an update that brings only that.
//!
//! A difference says itself what comes out of it: [`MAGIC`], the size and the SHA-256 of the new
//! program, and then Rune's patch, packed with zstd. The updater compares its file with the signed
//! list before any of it is read here.

use std::fs::{self, File};
use std::io::{self, Cursor, Read, Write};
use std::path::Path;

use sha2::{Digest as _, Sha256};

/// Copies that are out read only this form, so another form gets another magic and another file
/// name in the signed list.
const MAGIC: [u8; 8] = *b"MPLDIF\0\x01";
const HEAD: usize = MAGIC.len() + 8 + 32;
/// The best zstd has.
const LEVEL: i32 = 22;
/// How far back zstd looks, as a power of two. Unpacking needs that much memory, and more than
/// 8 MB gains less than one percent.
const WINDOW: u32 = 23;

const NAME: &str = "a name that cannot be used";

fn bad(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

/// Reads a little-endian number.
fn number(bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .rev()
        .fold(0, |number, byte| number << 8 | u64::from(*byte))
}

/// What turns `old` into `new`. For a program of 80 MB that takes a minute and a half and up to
/// 2.2 GB of memory.
pub fn make(old: &[u8], new: &[u8]) -> io::Result<Vec<u8>> {
    let patch = rune_patch::diff(old, new)?;
    let mut difference = MAGIC.to_vec();
    difference.extend((new.len() as u64).to_le_bytes());
    difference.extend(Sha256::digest(new));
    let mut packer = zstd::stream::write::Encoder::new(difference, LEVEL)?;
    packer.window_log(WINDOW)?;
    packer.write_all(&patch)?;
    packer.finish()
}

/// Writes to `new` what `difference` makes of `old`, and checks it against the hash the
/// difference carries. After an error nothing that was written may be used.
pub fn apply(old: &[u8], mut difference: impl Read, mut new: impl Write) -> io::Result<()> {
    let mut head = [0; HEAD];
    difference.read_exact(&mut head)?;
    let (magic, head) = head.split_at(MAGIC.len());
    let (size, sum) = head.split_at(8);
    if magic != MAGIC {
        return Err(bad("not a difference"));
    }
    let size = number(size);
    let patch = zstd::stream::read::Decoder::new(difference)?;
    let mut made = rune_patch::Reader::with_limit(patch, Cursor::new(old), size)?;
    let mut hash = Sha256::new();
    let mut piece = vec![0; 64 * 1024];
    loop {
        let count = made.read(&mut piece)?;
        if count == 0 {
            break;
        }
        hash.update(&piece[..count]);
        new.write_all(&piece[..count])?;
    }
    // A full disk behind a buffer would go unnoticed otherwise.
    new.flush()?;
    match made.bytes_written() == size && hash.finalize()[..] == *sum {
        true => Ok(()),
        false => Err(bad("the difference is for another program")),
    }
}

/// Whether a file of this name lies in the folder it is written to, and nowhere else.
fn inside(name: &str) -> bool {
    let plain = |part: &str| !matches!(part, "" | "." | "..") && !part.contains(['\\', ':', '\0']);
    name.split('/').all(plain)
}

/// The app folder of a Mac as one run of bytes, the same on every Mac: how many files there are,
/// then the name of each, whether it may run and its size, sorted by name, then all their
/// contents one after the other. Refuses what that cannot say: a link, an empty folder, a name
/// that is not text.
pub fn pack(folder: &Path) -> io::Result<Vec<u8>> {
    let mut files = Vec::new();
    find(folder, "", &mut files)?;
    files.sort();
    let mut packed = (files.len() as u32).to_le_bytes().to_vec();
    for (name, runs, size) in &files {
        packed.extend((name.len() as u32).to_le_bytes());
        packed.extend(name.as_bytes());
        packed.push(u8::from(*runs));
        packed.extend(size.to_le_bytes());
    }
    packed.reserve_exact(files.iter().map(|(_, _, size)| *size as usize).sum());
    for (name, _, size) in &files {
        if File::open(folder.join(name))?.read_to_end(&mut packed)? as u64 != *size {
            return Err(bad("a file changed while it was read"));
        }
    }
    Ok(packed)
}

/// Collects every file below `folder/under` with its name from `folder`, whether it may run and
/// its size.
fn find(folder: &Path, under: &str, files: &mut Vec<(String, bool, u64)>) -> io::Result<()> {
    let before = files.len();
    for entry in fs::read_dir(folder.join(under))? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name
            .to_str()
            .filter(|name| inside(name))
            .ok_or_else(|| bad(NAME))?;
        let name = match under {
            "" => name.to_owned(),
            _ => format!("{under}/{name}"),
        };
        // Of a link itself, not of what it leads to.
        let kind = entry.metadata()?;
        if kind.is_dir() {
            find(folder, &name, files)?;
        } else if kind.is_file() {
            files.push((name, runs(&kind), kind.len()));
        } else {
            return Err(bad("neither a file nor a folder"));
        }
    }
    match files.len() > before {
        true => Ok(()),
        false => Err(bad("an empty folder")),
    }
}

#[cfg(unix)]
fn runs(file: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt as _;

    file.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn runs(_: &fs::Metadata) -> bool {
    false
}

/// Writes the files in `packed` into `folder`, which must not be there yet. After an error a part
/// of it may be.
pub fn unpack(packed: &[u8], folder: &Path) -> io::Result<()> {
    let mut left = packed;
    let mut take = |count: u64| {
        let (taken, rest) = usize::try_from(count)
            .ok()
            .and_then(|count| left.split_at_checked(count))
            .ok_or_else(|| bad("cut off"))?;
        left = rest;
        Ok::<_, io::Error>(taken)
    };
    let mut files = Vec::new();
    for _ in 0..number(take(4)?) {
        let length = number(take(4)?);
        // Never beside the folder: Apple's signature is only looked at once all of it is written.
        let name = std::str::from_utf8(take(length)?)
            .ok()
            .filter(|name| inside(name))
            .ok_or_else(|| bad(NAME))?;
        let runs = take(1)? != [0];
        files.push((name, runs, number(take(8)?)));
    }
    fs::create_dir(folder)?;
    allow(folder, true)?;
    for (name, runs, size) in files {
        let to = folder.join(name);
        let mut parents: Vec<_> = to
            .ancestors()
            .skip(1)
            .take_while(|parent| *parent != folder)
            .collect();
        parents.reverse();
        for parent in parents {
            if !parent.is_dir() {
                fs::create_dir(parent)?;
                allow(parent, true)?;
            }
        }
        File::create_new(&to)?.write_all(take(size)?)?;
        allow(&to, runs)?;
    }
    match left.is_empty() {
        true => Ok(()),
        false => Err(bad("more than its table says")),
    }
}

/// Lets everybody on this Mac read `to`, and run it if `runs`, whatever this user's new files
/// allow.
#[cfg(unix)]
fn allow(to: &Path, runs: bool) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt as _;

    let mode = if runs { 0o755 } else { 0o644 };
    fs::set_permissions(to, fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn allow(_: &Path, _: bool) -> io::Result<()> {
    Ok(())
}

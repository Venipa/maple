//! Every command line that one part of the setup writes and another one reads: written and read here, so that they cannot
//! drift apart.

use std::{ffi::OsString, path::PathBuf};

/// What `maple.exe` can be told. Each of these stands alone: a link or a file that somebody opens cannot bring one along.
#[derive(Debug, PartialEq, Eq)]
pub enum Program {
    /// The window of the setup, from a folder under TEMP. `setup`: the file the user started, `at`: where the window of
    /// the unpacker stands, in pixels of the screen.
    Window {
        setup: PathBuf,
        at: Option<(i32, i32)>,
    },
    /// By [`crate::settle::bring`], as the coming program in the folder it was put into. `all`: for everyone.
    Settle { all: bool },
    /// What the list of programs in Windows starts.
    Remove { quiet: bool },
    /// The spare after a swap: waits for the end of that process, starts the new version, and takes its place back if that
    /// one dies.
    Watch(u32),
    /// As administrator, for everyone: puts in the update from this folder.
    Apply(PathBuf),
    /// As administrator, for everyone: this spare takes its place back.
    Back,
}

/// `name=value`, the value as it is: a path need not be text.
fn joined(name: &str, value: impl Into<OsString>) -> OsString {
    let mut arg = OsString::from(name);
    arg.push(value.into());
    arg
}

impl Program {
    pub fn words(&self) -> Vec<OsString> {
        let plain = |words: &[&str]| words.iter().map(|w| OsString::from(*w)).collect();
        match self {
            Program::Window { setup, at } => {
                let mut words = vec![joined("--setup=", setup)];
                words.extend(at.map(|(x, y)| format!("--at={x},{y}").into()));
                words
            }
            Program::Settle { all: false } => plain(&["--settle"]),
            Program::Settle { all: true } => plain(&["--settle", "--all"]),
            Program::Remove { quiet: false } => plain(&["--uninstall"]),
            Program::Remove { quiet: true } => plain(&["--uninstall", "--quiet"]),
            Program::Watch(pid) => vec![format!("--watch={pid}").into()],
            Program::Apply(from) => vec![joined("--apply=", from)],
            Program::Back => plain(&["--back"]),
        }
    }

    /// `args`: all there are, without the program's own name.
    pub fn read(args: &[OsString]) -> Option<Program> {
        let args: Vec<&str> = args.iter().map(|a| a.to_str()).collect::<Option<_>>()?;
        Some(match args[..] {
            ["--settle"] => Program::Settle { all: false },
            ["--settle", "--all"] => Program::Settle { all: true },
            ["--uninstall"] => Program::Remove { quiet: false },
            ["--uninstall", "--quiet"] => Program::Remove { quiet: true },
            ["--back"] => Program::Back,
            [one] => match one.split_once('=')? {
                ("--setup", setup) => Program::Window {
                    setup: setup.into(),
                    at: None,
                },
                ("--watch", pid) => Program::Watch(pid.parse().ok()?),
                ("--apply", from) => Program::Apply(from.into()),
                _ => return None,
            },
            [setup, at] => {
                let (x, y) = at.strip_prefix("--at=")?.split_once(',')?;
                Program::Window {
                    setup: setup.strip_prefix("--setup=")?.into(),
                    at: Some((x.parse().ok()?, y.parse().ok()?)),
                }
            }
            _ => return None,
        })
    }
}

/// What the unpacker can be told.
#[derive(Debug, PartialEq, Eq)]
pub enum Unpacker {
    Window,
    Quiet {
        all: bool,
        dir: Option<PathBuf>,
    },
    Sweep {
        pid: u32,
        files: Vec<PathBuf>,
    },
    /// Anything else does nothing: a mistyped word of a company must not open a window.
    Bad,
}

impl Unpacker {
    pub fn words(&self) -> Vec<OsString> {
        match self {
            Unpacker::Window | Unpacker::Bad => vec![],
            Unpacker::Quiet { all, dir } => {
                let mut words = vec![OsString::from("--quiet")];
                words.extend(all.then(|| "--all".into()));
                words.extend(dir.iter().map(|d| joined("--dir=", d)));
                words
            }
            Unpacker::Sweep { pid, files } => {
                let start = [OsString::from("--sweep"), pid.to_string().into()];
                let files = files.iter().map(OsString::from);
                start.into_iter().chain(files).collect()
            }
        }
    }

    /// `args`: without the program's own name.
    pub fn read(args: &[OsString]) -> Unpacker {
        let Some(args) = args.iter().map(|a| a.to_str()).collect::<Option<Vec<_>>>() else {
            return Unpacker::Bad;
        };
        match args[..] {
            [] => Unpacker::Window,
            ["--sweep", pid, ref files @ ..] => match pid.parse() {
                Ok(pid) if files.iter().all(|f| std::path::Path::new(f).is_absolute()) => {
                    Unpacker::Sweep {
                        pid,
                        files: files.iter().map(PathBuf::from).collect(),
                    }
                }
                _ => Unpacker::Bad,
            },
            ["--quiet", ref rest @ ..] => {
                let (mut all, mut dir) = (false, None);
                for &arg in rest {
                    match arg.strip_prefix("--dir=") {
                        Some(to) if dir.is_none() && !to.is_empty() => {
                            dir = Some(PathBuf::from(to))
                        }
                        None if arg == "--all" && !all => all = true,
                        _ => return Unpacker::Bad,
                    }
                }
                match all && dir.is_some() {
                    true => Unpacker::Bad,
                    false => Unpacker::Quiet { all, dir },
                }
            }
            _ => Unpacker::Bad,
        }
    }
}

/// The words as one line, for the calls of Windows that take the parameters of a program as one text
/// (`ShellExecuteExW`). Quoted as the C runtime, and Rust with it, takes them apart again.
pub fn line(words: &[OsString]) -> OsString {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    const SLASH: u16 = b'\\' as u16;
    const QUOTE: u16 = b'"' as u16;
    let mut all: Vec<u16> = vec![];
    for word in words {
        if !all.is_empty() {
            all.push(b' ' as u16);
        }
        let word: Vec<u16> = word.encode_wide().collect();
        let plain = !word.is_empty() && !word.iter().any(|&c| c == 32 || c == 9 || c == QUOTE);
        if plain {
            all.extend(word);
            continue;
        }
        all.push(QUOTE);
        let mut slashes = 0;
        for c in word {
            // Backslashes count double only before a quote.
            if c == QUOTE {
                all.extend(std::iter::repeat_n(SLASH, slashes + 1));
            }
            slashes = if c == SLASH { slashes + 1 } else { 0 };
            all.push(c);
        }
        all.extend(std::iter::repeat_n(SLASH, slashes));
        all.push(QUOTE);
    }
    OsString::from_wide(&all)
}

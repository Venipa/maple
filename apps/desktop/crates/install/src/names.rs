//! Every name by which Windows knows Maple: folders, registry keys, marks, links. Written here and nowhere else.
//! A debug build and one for trials have names of their own, so neither ever meets the Maple the owner of this PC uses.

/// The names of one kind of Maple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Names {
    /// What the user sees in the start menu and the list of programs. Also the program's folder and its entry in that
    /// list.
    pub name: &'static str,
    /// The program's own data folder and the stem of its instance pipe, as `storage::app_dir_name()` has it, and the
    /// links Windows hands to it.
    pub id: &'static str,
    /// Begins the names of the file types and is the key of the capabilities. No spaces: Windows allows none there.
    pub class: &'static str,
    /// The file of the program. One of its own for each kind: Windows keeps "Open with" by the file name alone.
    pub exe: &'static str,
    /// The coming one, beside it, before it takes its place.
    pub coming: &'static str,
    /// An update for everyone puts its own copy of the download here, in the program's folder.
    pub copy: &'static str,
    /// The instance pipe, there for as long as a Maple of this kind runs, whatever its version.
    pub pipe: &'static str,
    /// An event by which whoever starts the program hears that its window is there.
    pub open: &'static str,
    /// Its entry in the list of programs while Inno Setup put it on the PC, up to 1.5.0.
    pub inno: &'static str,
}

macro_rules! names {
    ($name:literal, $id:literal, $class:literal, $stem:literal, $inno:literal) => {
        Names {
            name: $name,
            id: $id,
            class: $class,
            exe: concat!($stem, ".exe"),
            coming: concat!($stem, ".new.exe"),
            copy: concat!($stem, ".update"),
            pipe: concat!(r"\\.\pipe\", $id, ".sock"),
            open: concat!("Local\\", $class, ".Open"),
            inno: $inno,
        }
    };
}

/// What an update must never change: an installed Maple would lose its place.
pub const RELEASE: Names = names!(
    "Maple",
    "maple",
    "Maple",
    "maple",
    "{182106BF-3C0E-4135-A742-98ACC7F3E426}_is1"
);
/// Debug builds.
pub const DEVELOPMENT: Names = names!(
    "Maple Dev",
    "maple.dev",
    "MapleDev",
    "maple-dev",
    "{7E0B3D52-4C1F-4D0B-9E57-5B1E6C2A9D01}_is1"
);
/// Builds made with `MAPLE_SETUP_KIND=test`: installed, updated and taken off for real beside the other two.
pub const TRIAL: Names = names!(
    "Maple Test",
    "maple.test",
    "MapleTest",
    "maple-test",
    "{7E0B3D52-4C1F-4D0B-9E57-5B1E6C2A9D02}_is1"
);

/// The names of this build.
pub const APP: Names = match option_env!("MAPLE_SETUP_KIND") {
    Some(kind) if is_test(kind) => TRIAL,
    _ if cfg!(debug_assertions) => DEVELOPMENT,
    _ => RELEASE,
};

/// `==` on text does not work in a constant yet.
const fn is_test(kind: &str) -> bool {
    matches!(kind.as_bytes(), b"test")
}

/// The version of this build, as the list of programs and the updater have it.
pub const VERSION: &str = match option_env!("MAPLE_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

/// Digits, letters, dots, a hyphen or a plus, and a digit first: "1.6.0", "1.6.0-nightly.3". It becomes part of a file
/// name, so nothing else gets through.
pub(crate) fn is_version(version: &str) -> bool {
    version.len() <= 64
        && version.starts_with(|c: char| c.is_ascii_digit())
        && version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+'))
}

impl Names {
    /// The program's name without `.exe`.
    fn stem(&self) -> &'static str {
        self.exe.trim_end_matches(".exe")
    }

    /// The program of `version` that was there before: a second name for the same file, until the new one has opened its
    /// window. A version that is not known is `0`.
    pub fn spare(&self, version: &str) -> String {
        format!("{}.{version}.exe", self.stem())
    }

    /// The version in a name that [`Names::spare`] gives, or none.
    pub fn spare_version<'a>(&self, name: &'a str) -> Option<&'a str> {
        let version = name
            .strip_prefix(self.stem())?
            .strip_prefix('.')?
            .strip_suffix(".exe")?;
        is_version(version).then_some(version)
    }

    /// Whether `name` is one that [`Names::spare`] gives.
    pub fn is_spare(&self, name: &str) -> bool {
        self.spare_version(name).is_some()
    }

    /// The file under TEMP that takes the last files away after a removal. It cannot delete itself: the next setup does.
    pub fn sweeper(&self, random: u32) -> String {
        format!("{}-sweep-{random:08x}.exe", self.id)
    }

    /// Whether `name` is one that [`Names::sweeper`] gives.
    pub fn is_sweeper(&self, name: &str) -> bool {
        name.strip_prefix(self.id)
            .and_then(|n| n.strip_prefix("-sweep-"))
            .and_then(|n| n.strip_suffix(".exe"))
            .is_some_and(|r| r.len() == 8 && r.bytes().all(|b| b.is_ascii_hexdigit()))
    }
}

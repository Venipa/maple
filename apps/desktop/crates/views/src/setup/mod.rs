//! The windows of Maple's own setup: putting it on the PC and taking it off again. They only show
//! and ask. The binary reads the command line, does the work behind [`Hooks`] and [`RemovalHooks`]
//! and hands each window the `Application` it runs on, built with Maple's asset source, which is
//! where the fonts and the mark come from.

mod install;
mod remove;
mod window;

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use install::install;
pub use remove::remove;

/// For whom Maple is set up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum For {
    Me,
    Everyone,
}

/// The Maple that is on the PC already, seen from the version of this setup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct There {
    /// Empty when the list of programs does not say which one it is.
    pub version: String,
    pub whom: For,
    pub is: Age,
    /// It runs, for this user: installing closes it.
    pub open: bool,
}

/// How the Maple that is there compares to the one this setup brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Age {
    Older,
    Same,
    Newer,
}

/// Why Maple did not go in, or not off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    /// Maple is open: for this user, or only for `others` who are signed in too.
    Open { others: bool },
    /// It is set up the other way. What to do about it, as one sentence.
    OtherWay(String),
    /// Cancelled, also where Windows asked for an administrator: nothing changed.
    NotAllowed,
    /// The download is not whole: nothing changed.
    Damaged,
    /// The drive is too full. `bytes` is what Maple needs there.
    Room { bytes: u64 },
    /// Anything else, as one sentence.
    Failed(String),
    /// Taken off, but some files stayed: which, and what to do, as sentences. Only the removal
    /// says it.
    Left(String),
}

/// What the window that installs needs to know.
pub struct Setup {
    /// The version this setup brings.
    pub version: String,
    pub there: Option<There>,
    /// Where it goes for one user, unless they choose another folder. Over a Maple that is there
    /// for them, its folder.
    pub mine: PathBuf,
    /// Where it goes for everyone. No choice there: only administrators may write to it.
    pub everyones: PathBuf,
    /// Where the window of the unpacker stands, in pixels of the screen: this one takes its place.
    pub at: Option<(i32, i32)>,
    pub hooks: Arc<dyn Hooks>,
}

/// How far an installation is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// It waits for the Maple that is open. Said only when that takes a while.
    Closing,
    /// From 0 to 1. Nothing of the old one is open any more.
    Copied(f32),
}

/// What the program does for the window that installs. Each call runs on a thread of its own and
/// may take its time.
pub trait Hooks: Send + Sync {
    /// The window is there: the unpacker's can go.
    fn shown(&self);
    /// `close`: the window said that a Maple that is open closes for this. `desktop`: the box of
    /// a first installation is ticked, so put a shortcut on the desktop. Over a Maple that is
    /// there it is `false`, and the shortcuts stay as they are.
    fn install(
        &self,
        whom: For,
        folder: &Path,
        close: bool,
        desktop: bool,
        tell: &dyn Fn(Step),
    ) -> Result<(), Trouble>;
    /// Stops `install`, for one user and as long as nothing has taken the place of the old one.
    /// `false`: too late.
    fn cancel(&self) -> bool;
    /// Opens Maple and returns once its window is there.
    fn open(&self, whom: For, folder: &Path);
    /// Opens the page with the download.
    fn download_page(&self);
}

/// What the window that takes Maple off needs to know.
pub struct Removal {
    pub whom: For,
    /// Whether sign-ins, settings and songs may go too. Not for everyone, where they are other
    /// people's.
    pub may_delete: bool,
    /// Maple runs, for this user: removing closes it.
    pub open: bool,
    pub hooks: Arc<dyn RemovalHooks>,
}

/// What the program does for the window that removes. Runs on a thread of its own.
pub trait RemovalHooks: Send + Sync {
    /// Takes Maple off, with the user's data if `delete`. `close`: the window said that a Maple
    /// that is open closes.
    fn remove(&self, delete: bool, close: bool) -> Result<(), Trouble>;
}

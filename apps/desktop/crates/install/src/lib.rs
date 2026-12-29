//! Maple puts itself on a PC with Windows, replaces itself and takes itself off. Shared by the unpacker, the updater and
//! `maple.exe`, so it knows nothing of GPUI, of texts for the user or of the data folders: those are handed in.
//! Empty on every other system.
#![cfg(windows)]

pub mod close;
pub mod command;
pub mod installed;
mod names;
pub mod opening;
pub mod packed;
pub mod place;
mod reg;
pub mod remove;
pub mod rights;
pub mod settle;
mod shortcut;
pub mod watch;

pub use names::{APP, DEVELOPMENT, Names, RELEASE, TRIAL, VERSION};
pub use packed::{Packed, pack};

use std::{
    ffi::OsStr,
    fmt, io,
    os::windows::ffi::OsStrExt,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, LocalFree},
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SECURITY_ATTRIBUTES,
    },
    System::Threading::{CreateMutexExW, OpenMutexW},
};

const SYNCHRONIZE: u32 = 0x0010_0000;

/// How a setup, an update for everyone and the removal end. For companies, winget and our own window: never change one.
pub mod code {
    pub const DONE: i32 = 0;
    pub const FAILED: i32 = 1;
    /// Maple is open.
    pub const OPEN: i32 = 2;
    /// It is set up the other way: for everyone, or for one user only.
    pub const OTHER_WAY: i32 = 3;
    /// Cancelled, or Windows was not allowed to go on as administrator.
    pub const NOT_ALLOWED: i32 = 4;
    pub const DAMAGED: i32 = 5;
    pub const NO_ROOM: i32 = 6;
}

/// Why a packed program did not come out whole.
#[derive(Debug)]
pub enum Fault {
    /// Not one of ours, cut off, or changed on the way.
    Damaged,
    /// Not enough room on the disk.
    Room,
    /// The one who asked for it stopped it.
    Stopped,
    Io(io::Error),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Damaged => f.write_str("the download is damaged"),
            Fault::Room => f.write_str("there is not enough room on the disk"),
            Fault::Stopped => f.write_str("it was cancelled"),
            Fault::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<io::Error> for Fault {
    fn from(e: io::Error) -> Fault {
        match e.kind() {
            io::ErrorKind::StorageFull => Fault::Room,
            _ => Fault::Io(e),
        }
    }
}

/// The text as Windows takes it: UTF-16 with a NUL at its end.
pub(crate) fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Sets the mark `<Class>.Update`, until this process ends: while it is there Maple does not start by hand, and no second setup
/// goes to work. False: another one holds it.
pub fn at_work() -> bool {
    // Asked again by the same process ("Try again" after a removal that could not start): it is ours already.
    static OURS: AtomicBool = AtomicBool::new(false);
    let held = OURS.load(Relaxed) || mark(&update_mark());
    OURS.store(held, Relaxed);
    held
}

fn update_mark() -> String {
    format!("{}.Update", APP.class)
}

/// Whether a setup, an update or a removal is at work in this session, this process included.
pub fn being_installed() -> bool {
    let name = wide(update_mark());
    // SAFETY: the name ends with NUL; the handle is closed once.
    unsafe {
        let mark = OpenMutexW(SYNCHRONIZE, 0, name.as_ptr());
        if !mark.is_null() {
            CloseHandle(mark);
        }
        !mark.is_null()
    }
}

/// Makes the mark. False: it is there already, or Windows says no.
fn mark(name: &str) -> bool {
    // Everyone may see it and nothing more: a mark of an administrator would else be hidden from the user's Maple.
    let all_may_see = wide(format!("D:(A;;{SYNCHRONIZE:#x};;;WD)"));
    let name = wide(name);
    let mut security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: std::ptr::null_mut(),
        bInheritHandle: 0,
    };
    // SAFETY: the texts end with NUL and outlive the calls, the descriptor is freed once after its only use. The handle of
    // a mark that was made stays open on purpose, until the process ends.
    unsafe {
        let to = &mut security.lpSecurityDescriptor;
        let none = std::ptr::null_mut();
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(all_may_see.as_ptr(), 1, to, none)
            == 0
        {
            return false;
        }
        let made = CreateMutexExW(&security, name.as_ptr(), 0, SYNCHRONIZE);
        let there = GetLastError() == ERROR_ALREADY_EXISTS;
        LocalFree(security.lpSecurityDescriptor);
        if there && !made.is_null() {
            CloseHandle(made);
        }
        !made.is_null() && !there
    }
}

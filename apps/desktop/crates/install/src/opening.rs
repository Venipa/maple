//! Whoever starts a program waits here until its window is there: the unpacker for the window of the setup, the setup for
//! Maple, and the old version for the new one after an update.

use crate::{APP, rights, wide};
use std::{
    io,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command},
    time::Duration,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, WAIT_OBJECT_0},
    System::Threading::{
        CREATE_NO_WINDOW, CreateEventW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, ResetEvent,
        SetEvent, WaitForMultipleObjects,
    },
};

/// How the wait ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Came {
    Open,
    /// The program ended without a window.
    Ended,
    /// It runs and has said nothing for as long as one wanted to wait.
    Late,
}

/// Made before the program is started. `name`: `APP.open`, or another one for the window of the setup.
pub struct Opening {
    event: OwnedHandle,
}

impl Opening {
    pub fn expect(name: &str) -> io::Result<Opening> {
        let name = wide(name);
        // SAFETY: the name ends with NUL; the handle gets one owner.
        unsafe {
            let event = CreateEventW(std::ptr::null(), 1, 0, name.as_ptr());
            if event.is_null() {
                return Err(io::Error::last_os_error());
            }
            // One that was there before may have been said already.
            ResetEvent(event);
            Ok(Opening {
                event: OwnedHandle::from_raw_handle(event),
            })
        }
    }

    /// `longest`: none waits as long as the program runs.
    pub fn wait(&self, program: &mut Child, longest: Option<Duration>) -> Came {
        let both = [self.event.as_raw_handle(), program.as_raw_handle()];
        let longest = longest.map_or(INFINITE, |d| {
            d.as_millis().min((INFINITE - 1).into()) as u32
        });
        // SAFETY: two live handles. With both signalled the first counts: the window was there.
        match unsafe { WaitForMultipleObjects(2, both.as_ptr(), 0, longest) } {
            WAIT_OBJECT_0 => Came::Open,
            n if n == WAIT_OBJECT_0 + 1 => Came::Ended,
            _ => Came::Late,
        }
    }
}

/// The name by which the window of the setup says that it is there.
pub fn of_setup() -> String {
    format!("{}.Setup", APP.open)
}

/// Said by the program once its window (or its icon beside the clock) is there. Nobody may be waiting.
pub fn opened(name: &str) {
    let name = wide(name);
    // SAFETY: the name ends with NUL; the handle is closed once.
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr());
        if !event.is_null() {
            SetEvent(event);
            CloseHandle(event);
        }
    }
}

/// The start of `program` in its own folder, without a console.
pub(crate) fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    command.creation_flags(CREATE_NO_WINDOW);
    if let Some(folder) = program.parent() {
        command.current_dir(folder);
    }
    command
}

/// Opens Maple and comes back once its window is there, or after 30 s.
pub fn start(program: &Path) -> io::Result<()> {
    // Never as administrator: Windows' own shell starts it as the user.
    if rights::elevated() {
        return as_the_shell(program);
    }
    let expected = Opening::expect(APP.open);
    let mut child = command(program).spawn()?;
    if let Ok(expected) = expected {
        expected.wait(&mut child, Some(Duration::from_secs(30)));
    }
    Ok(())
}

/// Hands a program or an address to the shell that runs already: it opens it with its own rights, not with ours.
pub fn as_the_shell(what: &Path) -> io::Result<()> {
    let windows = std::env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?;
    Command::new(PathBuf::from(windows).join("explorer.exe"))
        .arg(what)
        .spawn()
        .map(drop)
}

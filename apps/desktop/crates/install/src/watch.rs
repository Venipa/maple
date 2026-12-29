//! After an update the old version, as its own spare, starts the new one and waits for its window. If the new one dies
//! before that, the old one takes its place back and starts again.

use crate::{
    APP, at_work, close, code,
    command::{Program, line},
    opening::{Came, Opening, command},
    place, rights,
    settle::Pc,
    wide,
};
use std::{ffi::OsStr, path::Path};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    UI::WindowsAndMessaging::{
        GetSystemMetrics, IDYES, MB_SETFOREGROUND, MB_YESNO, MessageBoxW, SM_SHUTTINGDOWN,
    },
};

/// Set for the version before when it starts again because the new one did not open.
pub const WENT_BACK: &str = "MAPLE_WENT_BACK";

/// What the spare does once Maple, as process `pid`, has put a new version in its place. `question`: whether the version
/// before may come back, asked only where Maple is set up for everyone, before Windows asks for an administrator.
pub fn run(pid: u32, question: &str) -> i32 {
    // Without a limit: while the old one still saves, a new one would only hand itself over to it.
    // SAFETY: the handle is closed once; no handle means the process is gone already.
    unsafe {
        let old = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !old.is_null() {
            WaitForSingleObject(old, INFINITE);
            CloseHandle(old);
        }
    }
    let Ok(me) = std::env::current_exe() else {
        return code::FAILED;
    };
    let exe = me.with_file_name(APP.exe);
    let opening = Opening::expect(APP.open);
    match command(&exe).spawn() {
        Ok(mut new) => {
            // Without the event nobody can tell an open one from one that runs: then it is let be.
            let ended = opening.is_ok_and(|o| o.wait(&mut new, None) == Came::Ended);
            // 0 without a word: another Maple took it over, or it was quit. While Windows ends everything, an end says
            // nothing about the new one.
            // SAFETY: a plain question.
            let shutting_down = || unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 };
            if !ended || new.wait().is_ok_and(|s| s.success()) || shutting_down() {
                return code::DONE;
            }
        }
        Err(e) => log::warn!("install: the new version could not be started: {e}"),
    }
    let back = go_back(&me, &exe, question) && command(&exe).env(WENT_BACK, "1").spawn().is_ok();
    match back {
        true => code::DONE,
        false => code::FAILED,
    }
}

fn go_back(me: &Path, exe: &Path, question: &str) -> bool {
    let everyone = me
        .parent()
        .is_some_and(|f| Pc::real().names_folder(true, f));
    if !everyone {
        return place::back(exe, me)
            .inspect_err(|e| log::warn!("install: the version before could not come back: {e}"))
            .is_ok();
    }
    let (question, title) = (wide(question), wide(APP.name));
    // SAFETY: both texts end with NUL and outlive the call.
    let answer = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            question.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_SETFOREGROUND,
        )
    };
    answer == IDYES && elevated(me, &line(&Program::Back.words())) == Some(code::DONE)
}

/// As administrator: this spare takes its place back, and the list of programs names its version again. Starts nothing
/// from the folder, which others may be able to write to.
pub fn back() -> i32 {
    let mut pc = Pc::real();
    let me = pc.exe.clone();
    let folder = pc.folder().to_owned();
    let spare = me
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| APP.is_spare(n));
    if !spare || !pc.names_folder(true, &folder) || close::runs() || !at_work() {
        return code::FAILED;
    }
    pc.exe = folder.join(APP.exe);
    match place::back(&pc.exe, &me).and_then(|()| pc.tell_windows(true, &folder)) {
        Ok(()) => code::DONE,
        Err(e) => {
            log::warn!("install: the version before could not come back: {e}");
            code::FAILED
        }
    }
}

/// Starts a program as administrator and waits for its end. None: it did not start, or Windows was not allowed to.
pub fn elevated(program: &Path, parameters: &OsStr) -> Option<i32> {
    rights::run_as_administrator(program, parameters, || {})
        .ok()
        .filter(|&code| code != code::NOT_ALLOWED)
}

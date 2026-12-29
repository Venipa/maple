//! The command line of Inno Setup, by which every Maple up to 1.5.0 starts its update:
//! `Maple-Setup.exe /SILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER|/ALLUSERS /relaunch=1`. Companies have it in their
//! scripts too.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

use install::{APP, command::Unpacker, installed::installed, rights};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    },
};

use crate::files::unseen;

/// How long a Maple that started its update may take to end. The setup then says that it is open.
const PATIENCE: u32 = 60_000;

/// What the words mean, and whether Maple is to be opened afterwards (`/relaunch=1`). None: they are not Inno's. A switch
/// that means nothing here is passed over, as Inno did; without `/SILENT` or `/VERYSILENT` the window comes.
pub fn read(args: &[OsString]) -> Option<(Unpacker, bool)> {
    if !args.first()?.to_str()?.starts_with('/') {
        return None;
    }
    let (mut quiet, mut all, mut dir, mut reopen) = (false, None, None, false);
    for arg in args {
        let Some(arg) = arg.to_str().filter(|arg| arg.starts_with('/')) else {
            return Some((Unpacker::Bad, false));
        };
        let (name, value) = arg.split_once('=').unwrap_or((arg, ""));
        match name.to_ascii_uppercase().as_str() {
            "/SILENT" | "/VERYSILENT" => quiet = true,
            "/ALLUSERS" => all = Some(true),
            "/CURRENTUSER" => all = Some(false),
            "/DIR" => dir = Some(PathBuf::from(value)),
            "/RELAUNCH" => reopen = value == "1",
            _ => {}
        }
    }
    if !quiet {
        return Some((Unpacker::Window, false));
    }
    // Inno went on as it had installed before.
    let all = all.unwrap_or_else(|| installed(false).is_none() && installed(true).is_some());
    let asked = match dir {
        // As with `--all --dir=`: what everyone runs lies where only an administrator can write.
        Some(_) if all => Unpacker::Bad,
        dir => Unpacker::Quiet { all, dir },
    };
    Some((asked, reopen))
}

/// Waits until the Maple that started this program has ended: it still has to save, and its file is in use.
pub fn wait_for_starter() {
    let Some(maple) = starter() else {
        return;
    };
    // SAFETY: a handle of our own, closed once. None: that process has ended.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, maple);
        if !process.is_null() {
            WaitForSingleObject(process, PATIENCE);
            CloseHandle(process);
        }
    }
}

/// The process that started this one, if it is a Maple.
fn starter() -> Option<u32> {
    // Each process with the one that started it and the name of its file.
    let mut all: Vec<(u32, u32, String)> = Vec::new();
    // SAFETY: the entry says its size, and the snapshot is closed once.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let name = entry
                .szExeFile
                .split(|&c| c == 0)
                .next()
                .unwrap_or_default();
            let name = String::from_utf16_lossy(name);
            all.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    let me = std::process::id();
    let (_, parent, _) = all.iter().find(|(id, ..)| *id == me)?;
    all.iter()
        .find(|(id, _, name)| id == parent && name.eq_ignore_ascii_case(APP.exe))
        .map(|(id, ..)| *id)
}

/// Opens the Maple that is set up, never with an administrator's rights: tools that manage windows could not reach it.
pub fn reopen(all: bool) {
    let Some(there) = installed(all) else {
        return;
    };
    let maple = there.folder.join(APP.exe);
    let mut command = match (rights::raised(), std::env::var_os("SystemRoot")) {
        // The shell starts it, with the rights the user has there.
        (true, Some(windows)) => {
            let mut shell = unseen(Path::new(&windows).join("explorer.exe"));
            shell.arg(&maple);
            shell
        }
        _ => unseen(&maple),
    };
    // Nobody is left to tell when it does not start: its shortcut is still there.
    let _ = command.current_dir(&there.folder).spawn();
}

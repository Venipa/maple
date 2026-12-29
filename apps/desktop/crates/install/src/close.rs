//! Whether a Maple runs, and closing it for a setup or a removal the way Windows asks programs to end for one: it saves and
//! ends by itself. Nobody is killed: one that does not end stays open, and the window says so.
//!
//! Every version of Maple, with a window or only beside the clock, holds the instance pipe and has the hidden window of
//! GPUI that hears the end of a session. The windows of a setup or a removal have the hidden one too, but not the pipe.

use crate::{APP, place, wide};
use std::{
    ffi::OsString,
    io,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    time::Duration,
};
use windows_sys::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, HWND, INVALID_HANDLE_VALUE, LPARAM},
        System::{
            Diagnostics::ToolHelp::{
                CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
                TH32CS_SNAPPROCESS,
            },
            Pipes::WaitNamedPipeW,
            RemoteDesktop::ProcessIdToSessionId,
            Threading::{
                OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
                PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, WaitForSingleObject,
            },
        },
        UI::WindowsAndMessaging::{
            ENDSESSION_CLOSEAPP, EnumWindows, GetClassNameW, GetWindowThreadProcessId,
            SMTO_ABORTIFHUNG, SendMessageTimeoutW, SendNotifyMessageW, WM_ENDSESSION,
            WM_QUERYENDSESSION,
        },
    },
    core::BOOL,
};

/// The hidden window with which GPUI hears the request: now, and up to Maple 1.2.
const HEARS: [&str; 2] = ["GpuiFast::PlatformWindow", "Zed::PlatformWindow"];
/// Milliseconds for an answer.
const ANSWER: u32 = 10_000;
/// From the last answer to the end.
const END: Duration = Duration::from_secs(20);
const FOR_A_SETUP: LPARAM = ENDSESSION_CLOSEAPP as LPARAM;

/// Whether any Maple of this kind runs on this PC, from whatever folder.
pub fn runs() -> bool {
    let pipe = wide(APP.pipe);
    // SAFETY: the name ends with NUL. Only asks for the pipe and does not connect.
    let free = unsafe { WaitNamedPipeW(pipe.as_ptr(), 1) != 0 };
    free || io::Error::last_os_error().raw_os_error() != Some(ERROR_FILE_NOT_FOUND as i32)
}

/// Whether the Maple of this user runs from `folder`.
pub fn runs_here(folder: &Path) -> bool {
    runs() && !running(&folder.join(APP.exe)).is_empty()
}

/// Whether the Maple of somebody else who is signed in runs from `folder`. One whose folder Windows does not tell counts.
pub fn runs_elsewhere(folder: &Path) -> bool {
    let program = place::full(&folder.join(APP.exe));
    runs()
        && processes().into_iter().any(|pid| {
            !in_this_session(pid)
                && open(pid, PROCESS_QUERY_LIMITED_INFORMATION)
                    .and_then(|process| program_of(&process))
                    .is_none_or(|theirs| place::same(&place::full(&theirs), &program))
        })
}

/// Asks every Maple of this session that runs from `program`, and comes back once they have ended or do not.
pub fn close(program: &Path) {
    let mut all = running(program);
    all.retain(|(window, _)| {
        let yes = ask(*window, WM_QUERYENDSESSION, false);
        match yes {
            // It may be gone before it can answer.
            true => _ = ask(*window, WM_ENDSESSION, true),
            // As Windows does it: it hears that it goes on.
            // SAFETY: plain numbers to a window; one that is gone is an error.
            false => unsafe {
                SendNotifyMessageW(*window, WM_ENDSESSION, 0, FOR_A_SETUP);
            },
        }
        yes
    });
    for (_, process) in all {
        // SAFETY: the handle is ours until the end of this round.
        unsafe { WaitForSingleObject(process.as_raw_handle(), END.as_millis() as u32) };
    }
}

/// Whether the window said yes in time.
fn ask(window: HWND, message: u32, ends: bool) -> bool {
    let mut answer = 0;
    // SAFETY: plain numbers to a window, and the answer outlives the call; a window that is gone is an error.
    let sent = unsafe {
        SendMessageTimeoutW(
            window,
            message,
            ends.into(),
            FOR_A_SETUP,
            SMTO_ABORTIFHUNG,
            ANSWER,
            &mut answer,
        )
    };
    sent != 0 && answer != 0
}

/// Whom to ask: the window, and its process. Never this process, which may be the same program.
fn running(program: &Path) -> Vec<(HWND, OwnedHandle)> {
    unsafe extern "system" fn each(window: HWND, all: LPARAM) -> BOOL {
        let mut class = [0; 64];
        // SAFETY: the window was just listed; `all` points to the list of the caller.
        unsafe {
            let length = GetClassNameW(window, class.as_mut_ptr(), class.len() as i32) as usize;
            if HEARS.contains(&String::from_utf16_lossy(&class[..length]).as_str()) {
                (*(all as *mut Vec<HWND>)).push(window);
            }
        }
        1
    }
    let (program, mut windows) = (place::full(program), Vec::<HWND>::new());
    // SAFETY: `each` has the right form and gets the address of `windows`, which outlives the call.
    unsafe { EnumWindows(Some(each), (&raw mut windows) as LPARAM) };
    let process_of = |window: HWND| {
        let mut pid = 0;
        // SAFETY: a plain question.
        unsafe { GetWindowThreadProcessId(window, &mut pid) };
        // One of another user, or one with more rights, gives no handle.
        let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE)?;
        let ours = pid != std::process::id()
            && place::same(&place::full(&program_of(&process)?), &program);
        ours.then_some((window, process))
    };
    windows.into_iter().filter_map(process_of).collect()
}

fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
    // SAFETY: a handle of our own, with one owner.
    unsafe {
        let process = OpenProcess(access, 0, pid);
        (!process.is_null()).then(|| OwnedHandle::from_raw_handle(process))
    }
}

/// Every process whose file has the name of the program.
fn processes() -> Vec<u32> {
    let mut found = vec![];
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the list is ours and closed by its owner; the entry has its true size.
    unsafe {
        let list = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if list == INVALID_HANDLE_VALUE {
            return found;
        }
        let list = OwnedHandle::from_raw_handle(list);
        let mut more = Process32FirstW(list.as_raw_handle(), &mut entry);
        while more != 0 {
            let name = entry.szExeFile;
            let end = name.iter().position(|&c| c == 0).unwrap_or(name.len());
            if String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case(APP.exe) {
                found.push(entry.th32ProcessID);
            }
            more = Process32NextW(list.as_raw_handle(), &mut entry);
        }
    }
    found
}

fn in_this_session(pid: u32) -> bool {
    let (mut theirs, mut ours) = (0, 0);
    // SAFETY: two plain questions.
    unsafe {
        ProcessIdToSessionId(std::process::id(), &mut ours);
        // One that has ended meanwhile is nobody's.
        ProcessIdToSessionId(pid, &mut theirs) == 0 || theirs == ours
    }
}

/// The file a process runs from.
fn program_of(process: &OwnedHandle) -> Option<PathBuf> {
    let mut path = vec![0u16; 32_768];
    let mut length = path.len() as u32;
    // SAFETY: Windows writes at most `length` signs into `path`.
    let said = unsafe {
        QueryFullProcessImageNameW(
            process.as_raw_handle(),
            PROCESS_NAME_WIN32,
            path.as_mut_ptr(),
            &mut length,
        )
    };
    (said != 0).then(|| OsString::from_wide(&path[..length as usize]).into())
}

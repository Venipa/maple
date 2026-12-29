//! With or without the rights of an administrator.

use crate::{code, place, wide};
use std::{
    ffi::{OsStr, c_void},
    io,
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::{
    Win32::{
        Foundation::{
            CloseHandle, ERROR_CANCELLED, GetLastError, HANDLE, HWND, LPARAM, WAIT_TIMEOUT,
        },
        Security::{
            DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TOKEN_ADJUST_DEFAULT,
            TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE, TOKEN_QUERY,
            TokenElevation, TokenElevationType, TokenElevationTypeFull, TokenPrimary,
        },
        System::{
            Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx},
            Environment::GetCommandLineW,
            Threading::{
                CreateProcessWithTokenW, GetCurrentProcess, GetExitCodeProcess, INFINITE,
                OpenProcess, OpenProcessToken, PROCESS_INFORMATION,
                PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW, WaitForSingleObject,
            },
        },
        UI::{
            Shell::{
                SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW,
                ShellExecuteExW,
            },
            WindowsAndMessaging::{
                EnumWindows, GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId,
                IsWindowVisible, SW_SHOWNORMAL,
            },
        },
    },
    core::BOOL,
};

/// One number of the token of `process`, 0 where Windows does not say.
fn token_fact(process: HANDLE, class: i32) -> u32 {
    let (mut token, mut fact, mut size) = (null_mut(), 0u32, 0);
    // SAFETY: the number with its size; the token is closed once.
    unsafe {
        if OpenProcessToken(process, TOKEN_QUERY, &mut token) != 0 {
            GetTokenInformation(token, class, (&raw mut fact).cast::<c_void>(), 4, &mut size);
            CloseHandle(token);
        }
    }
    fact
}

/// With the rights of an administrator, however it came to them.
pub fn elevated() -> bool {
    // SAFETY: the pseudo handle of this process.
    token_fact(unsafe { GetCurrentProcess() }, TokenElevation) != 0
}

/// Raised above the user's usual rights ("Run as administrator"): there is a user without them to go back to. Not so
/// where Windows asks nobody and every program of an administrator has them all.
pub fn raised() -> bool {
    // SAFETY: the pseudo handle of this process.
    token_fact(unsafe { GetCurrentProcess() }, TokenElevationType) == TokenElevationTypeFull as u32
}

fn ended(process: HANDLE) -> i32 {
    let mut said = code::FAILED as u32;
    // SAFETY: a process handle of our own, closed once.
    unsafe {
        WaitForSingleObject(process, INFINITE);
        GetExitCodeProcess(process, &mut said);
        CloseHandle(process);
    }
    said as i32
}

/// The same command line once more as the user who is signed in, with the rights of the shell; its exit code.
pub fn as_the_user() -> i32 {
    let Ok(me) = std::env::current_exe() else {
        return code::FAILED;
    };
    // SAFETY: every handle is closed once; the command line is a copy that Windows may write to.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        let shell = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        // A raised shell would send us round in a circle.
        if shell.is_null() || token_fact(shell, TokenElevationType) == TokenElevationTypeFull as u32
        {
            return code::FAILED;
        }
        let (mut theirs, mut token) = (null_mut(), null_mut());
        let wanted = TOKEN_QUERY
            | TOKEN_DUPLICATE
            | TOKEN_ASSIGN_PRIMARY
            | TOKEN_ADJUST_DEFAULT
            | TOKEN_ADJUST_SESSIONID;
        let copied = OpenProcessToken(shell, TOKEN_DUPLICATE, &mut theirs) != 0
            && DuplicateTokenEx(
                theirs,
                wanted,
                null(),
                SecurityImpersonation,
                TokenPrimary,
                &mut token,
            ) != 0;
        let line = GetCommandLineW();
        let length = (0..).take_while(|&i| *line.add(i) != 0).count();
        let mut line = std::slice::from_raw_parts(line, length + 1).to_vec();
        let mut start: STARTUPINFOW = std::mem::zeroed();
        start.cb = size_of::<STARTUPINFOW>() as u32;
        let mut run: PROCESS_INFORMATION = std::mem::zeroed();
        let started = copied
            && CreateProcessWithTokenW(
                token,
                0,
                wide(me).as_ptr(),
                line.as_mut_ptr(),
                0,
                null(),
                null(),
                &start,
                &mut run,
            ) != 0;
        for handle in [shell, theirs, token] {
            if !handle.is_null() {
                CloseHandle(handle);
            }
        }
        if !started {
            return code::FAILED;
        }
        CloseHandle(run.hThread);
        ended(run.hProcess)
    }
}

/// This program once more, after Windows has asked for an administrator; its exit code.
pub fn as_administrator(arguments: &OsStr) -> i32 {
    std::env::current_exe()
        .and_then(|me| run_as_administrator(&me, arguments, || {}))
        .unwrap_or(code::FAILED)
}

/// Starts `file` as administrator and waits for its end: its exit code. A refused question is `code::NOT_ALLOWED`. Nobody
/// can change the file from here until it runs. `look` is called every 50 ms.
pub fn run_as_administrator(
    file: &Path,
    arguments: &OsStr,
    mut look: impl FnMut(),
) -> io::Result<i32> {
    let held = place::held(file)?;
    let (verb, file, arguments) = (wide("runas"), wide(file), wide(arguments));
    let mut start = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: our_window(),
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        lpParameters: arguments.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: the texts end with NUL and outlive the call; the process handle is ours and closed once.
    unsafe {
        CoInitializeEx(
            null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        );
        if ShellExecuteExW(&mut start) == 0 {
            return match GetLastError() {
                ERROR_CANCELLED => Ok(code::NOT_ALLOWED),
                e => Err(io::Error::from_raw_os_error(e as i32)),
            };
        }
        if start.hProcess.is_null() {
            return Err(io::Error::other("windows gave no process"));
        }
        // It runs: it may now move its own file.
        drop(held);
        while WaitForSingleObject(start.hProcess, 50) == WAIT_TIMEOUT {
            look();
        }
        Ok(ended(start.hProcess))
    }
}

/// Our own window, or else the one in front, to own the question of Windows: without an owner it only shows in the taskbar.
fn our_window() -> HWND {
    unsafe extern "system" fn each(window: HWND, found: LPARAM) -> BOOL {
        let mut process = 0;
        // SAFETY: the window was just listed; `found` points to the HWND of the caller.
        unsafe {
            GetWindowThreadProcessId(window, &mut process);
            if process == std::process::id() && IsWindowVisible(window) != 0 {
                *(found as *mut HWND) = window;
                return 0;
            }
        }
        1
    }
    let mut found: HWND = null_mut();
    // SAFETY: `each` has the right form and gets the address of `found`, which outlives the call.
    unsafe {
        EnumWindows(Some(each), (&raw mut found) as LPARAM);
        match found.is_null() {
            true => GetForegroundWindow(),
            false => found,
        }
    }
}

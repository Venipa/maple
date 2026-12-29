//! The little of the registry that setup and removal need.

use crate::wide;
use std::{io, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, HKEY_USERS, KEY_READ, REG_DWORD, REG_SZ,
        RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyExW, RegDeleteKeyValueW, RegDeleteTreeW,
        RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW, RegSetKeyValueW,
    },
};

/// One of the roots of Windows. The names below it begin where those of Windows do ("Software\\…").
#[derive(Clone, Copy, Debug)]
pub struct Root(isize);

impl Root {
    pub fn user() -> Root {
        Root(HKEY_CURRENT_USER as isize)
    }

    pub fn machine() -> Root {
        Root(HKEY_LOCAL_MACHINE as isize)
    }

    /// Every user whose registry is loaded, by SID.
    pub fn users() -> Root {
        Root(HKEY_USERS as isize)
    }

    fn key(self) -> HKEY {
        self.0 as HKEY
    }

    /// A text. One with variables in it comes back with what they stand for.
    pub fn text(self, sub: &str, name: &str) -> Option<String> {
        let (sub, name) = (wide(sub), wide(name));
        let mut data = vec![0u16; 2048];
        let mut bytes = (data.len() * 2) as u32;
        // SAFETY: the names end with NUL, and `bytes` says how much room `data` has.
        let done = unsafe {
            RegGetValueW(
                self.key(),
                sub.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                data.as_mut_ptr().cast(),
                &mut bytes,
            )
        };
        (done == ERROR_SUCCESS).then(|| {
            let text = String::from_utf16_lossy(&data[..bytes as usize / 2]);
            text.trim_end_matches('\0').to_owned()
        })
    }

    pub fn set(self, sub: &str, name: &str, value: &str) -> io::Result<()> {
        let value = wide(value);
        // SAFETY: the text with its length in bytes.
        unsafe { self.write(sub, name, REG_SZ, value.as_ptr().cast(), value.len() * 2) }
    }

    pub fn set_number(self, sub: &str, name: &str, value: u32) -> io::Result<()> {
        // SAFETY: a number of four bytes.
        unsafe { self.write(sub, name, REG_DWORD, (&raw const value).cast(), 4) }
    }

    /// # Safety
    /// `data` has `bytes` bytes.
    unsafe fn write(
        &self,
        sub: &str,
        name: &str,
        kind: u32,
        data: *const std::ffi::c_void,
        bytes: usize,
    ) -> io::Result<()> {
        let (sub, name) = (wide(sub), wide(name));
        // SAFETY: the names end with NUL and outlive the call, and the caller vouches for the data.
        ok(unsafe {
            RegSetKeyValueW(
                self.key(),
                sub.as_ptr(),
                name.as_ptr(),
                kind,
                data,
                bytes as u32,
            )
        })
    }

    fn open(self, sub: &str) -> Option<Key> {
        let sub = wide(sub);
        let mut key = null_mut();
        // SAFETY: the name ends with NUL; `Key` closes what was opened.
        let done = unsafe { RegOpenKeyExW(self.key(), sub.as_ptr(), 0, KEY_READ, &mut key) };
        (done == ERROR_SUCCESS).then_some(Key(key))
    }

    pub fn has(self, sub: &str) -> bool {
        self.open(sub).is_some()
    }

    /// The names of the keys below one.
    pub fn below(self, sub: &str) -> Vec<String> {
        let Some(key) = self.open(sub) else {
            return vec![];
        };
        let mut all = vec![];
        for n in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            let none = null_mut();
            // SAFETY: `length` says how much room `name` has, and nothing else is asked for.
            let done = unsafe {
                RegEnumKeyExW(
                    key.0,
                    n,
                    name.as_mut_ptr(),
                    &mut length,
                    null_mut(),
                    none,
                    null_mut(),
                    null_mut(),
                )
            };
            if done != ERROR_SUCCESS {
                break;
            }
            all.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        all
    }

    /// A key and all below it. Fine if it is not there.
    pub fn delete(self, sub: &str) -> io::Result<()> {
        let sub = wide(sub);
        // SAFETY: the name ends with NUL.
        gone(unsafe { RegDeleteTreeW(self.key(), sub.as_ptr()) })
    }

    /// Fine if it is not there.
    pub fn delete_value(self, sub: &str, name: &str) -> io::Result<()> {
        let (sub, name) = (wide(sub), wide(name));
        // SAFETY: the names end with NUL.
        gone(unsafe { RegDeleteKeyValueW(self.key(), sub.as_ptr(), name.as_ptr()) })
    }

    /// Only one without keys below it, and without values.
    pub fn delete_empty(self, sub: &str) {
        let Some(key) = self.open(sub) else { return };
        let mut values = 1;
        // SAFETY: asks for the number of values only.
        let asked = unsafe {
            RegQueryInfoKeyW(
                key.0,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
                &mut values,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        drop(key);
        if asked == ERROR_SUCCESS && values == 0 {
            let sub = wide(sub);
            // SAFETY: the name ends with NUL. Windows refuses while there are keys below.
            unsafe { RegDeleteKeyExW(self.key(), sub.as_ptr(), 0, 0) };
        }
    }
}

/// An open key, closed once.
struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: opened by `Root::open`.
        unsafe { RegCloseKey(self.0) };
    }
}

fn ok(done: u32) -> io::Result<()> {
    match done {
        ERROR_SUCCESS => Ok(()),
        e => Err(io::Error::from_raw_os_error(e as i32)),
    }
}

fn gone(done: u32) -> io::Result<()> {
    match done {
        ERROR_FILE_NOT_FOUND => Ok(()),
        done => ok(done),
    }
}

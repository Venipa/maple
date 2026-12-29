//! Where this Maple is set up already, from the list of programs in Windows. Read by the unpacker before there is a program,
//! by the setup and by the updater.

use crate::{APP, Names, reg::Root};
use std::{os::windows::ffi::OsStringExt, path::PathBuf, ptr::null_mut};
use windows_sys::{
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_LocalAppData, FOLDERID_ProgramFiles, SHGetKnownFolderPath},
    },
    core::GUID,
};

pub(crate) const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

/// One Maple in the list of programs, whose program is really there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub folder: PathBuf,
    /// As the setup wrote it. Empty: it cannot be read.
    pub version: String,
    /// By Inno Setup (`APP.inno`), as before Maple set itself up.
    pub inno: bool,
}

/// `all`: for everyone on this PC, else for this user.
pub fn installed(all: bool) -> Option<Installed> {
    let root = match all {
        true => Root::machine(),
        false => Root::user(),
    };
    installed_in(&root, &APP)
}

/// Where it goes unless somebody names another folder: where it is, else the usual place. The entry for everyone is
/// written by administrators only, so it can be believed also by one; what lies in that folder can not (see `place`).
pub fn folder(all: bool) -> PathBuf {
    installed(all).map_or_else(|| usual(all), |there| there.folder)
}

fn usual(all: bool) -> PathBuf {
    let base = known(match all {
        true => &FOLDERID_ProgramFiles,
        false => &FOLDERID_LocalAppData,
    });
    // Without it Windows is broken: an empty path lets every write after fail.
    match (base.as_os_str().is_empty(), all) {
        (true, _) => PathBuf::new(),
        (false, true) => base.join(APP.name),
        (false, false) => base.join("Programs").join(APP.name),
    }
}

/// A folder of Windows, asked of Windows: a user can set a variable like %ProgramFiles% to anything. Empty: there is none.
pub(crate) fn known(id: &GUID) -> PathBuf {
    let mut text = null_mut();
    // SAFETY: Windows gives a text that ends with NUL, or none; either way it is freed once.
    unsafe {
        let said = SHGetKnownFolderPath(id, 0, null_mut(), &mut text);
        let path = match said >= 0 {
            true => {
                let length = (0..).take_while(|&i| *text.add(i) != 0).count();
                std::ffi::OsString::from_wide(std::slice::from_raw_parts(text, length)).into()
            }
            false => PathBuf::new(),
        };
        CoTaskMemFree(text.cast());
        path
    }
}

/// `root`: the hive whose `Software` holds the list of programs.
pub(crate) fn installed_in(root: &Root, app: &Names) -> Option<Installed> {
    [(app.name, false), (app.inno, true)]
        .into_iter()
        .find_map(|(id, inno)| {
            let key = format!(r"{UNINSTALL}\{id}");
            let path = inno
                .then(|| root.text(&key, "Inno Setup: App Path"))
                .flatten();
            let folder = path.or_else(|| root.text(&key, "InstallLocation"))?;
            // Inno writes it with a backslash at its end.
            let folder: PathBuf = PathBuf::from(folder).components().collect();
            // An entry whose folder has no program any more does not count.
            (folder.is_absolute() && folder.join(app.exe).is_file()).then(|| Installed {
                version: root.text(&key, "DisplayVersion").unwrap_or_default(),
                folder,
                inno,
            })
        })
}

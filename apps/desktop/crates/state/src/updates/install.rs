use std::path::{Path, PathBuf};
#[cfg(unix)]
use std::process::Command;
use std::sync::OnceLock;

#[cfg(unix)]
use anyhow::Context as _;
use anyhow::Result;

use super::list::Listed;
#[cfg(target_os = "windows")]
use super::program;

/// What a release calls the builds for this system.
#[cfg(target_os = "windows")]
pub(super) const TARGET: &str = match cfg!(target_arch = "aarch64") {
    true => "windows-arm64",
    false => "windows-x64",
};
#[cfg(target_os = "macos")]
const TARGET: &str = match cfg!(target_arch = "aarch64") {
    true => "macos-arm64",
    false => "macos-x64",
};
#[cfg(target_os = "windows")]
const INSTALLER: &str = match cfg!(target_arch = "aarch64") {
    true => "Maple-Setup-arm64.exe",
    false => "Maple-Setup.exe",
};
/// Where Homebrew keeps the stable and the nightly cask, on Apple silicon and on Intel. Any of
/// them existing means Homebrew owns /Applications/Maple.app, though not a copy installed
/// anywhere else.
#[cfg(target_os = "macos")]
const CASKROOMS: [&str; 4] = [
    "/opt/homebrew/Caskroom/maple",
    "/opt/homebrew/Caskroom/maple-nightly",
    "/usr/local/Caskroom/maple",
    "/usr/local/Caskroom/maple-nightly",
];

/// How this copy of Maple was installed, which decides whether it may replace itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Install {
    /// An install the list of programs in Windows names, by Maple's own setup or by Inno Setup.
    #[cfg(target_os = "windows")]
    Setup {
        exe: PathBuf,
        /// For all users, which takes an administrator to change.
        everyone: bool,
        /// Which file this process runs from, whatever its name is by now.
        file: [u32; 3],
    },
    /// An app bundle Maple can write beside, outside Homebrew and the Nix store.
    #[cfg(target_os = "macos")]
    Bundle(PathBuf),
    /// An AppImage, replaced file for file.
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    AppImage(PathBuf),
    /// A package manager or a portable copy, either of which Maple leaves alone.
    Managed,
}

impl Install {
    /// Works out how Maple was installed, once per run.
    pub(super) fn current() -> &'static Self {
        static CURRENT: OnceLock<Install> = OnceLock::new();
        CURRENT.get_or_init(detect)
    }

    pub(super) fn updates_itself(&self) -> bool {
        *self != Self::Managed
    }

    /// Whether a release asset is the one this install updates from.
    pub(super) fn wants(&self, asset: &str) -> bool {
        match self {
            #[cfg(target_os = "windows")]
            Self::Setup { .. } => asset == INSTALLER,
            #[cfg(target_os = "macos")]
            Self::Bundle(_) => asset.ends_with(&format!("-{TARGET}.dmg")),
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            Self::AppImage(_) => asset.ends_with(&format!("-{}.AppImage", std::env::consts::ARCH)),
            Self::Managed => false,
        }
    }

    /// What a release calls the asset that brings only the difference between the running version
    /// and `offered`. `None` for an install that takes whole packages only.
    #[cfg(any(target_os = "windows", target_os = "macos"))]
    pub(super) fn difference(&self, offered: &str) -> Option<String> {
        self.updates_itself().then(|| {
            let running = super::version();
            format!("maple-v{offered}-{TARGET}-from-{running}.diff")
        })
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    pub(super) fn difference(&self, _: &str) -> Option<String> {
        None
    }

    /// Readies a downloaded whole package of the version `offered`, so that [`Self::swap`] only
    /// has to move it into place. Returns the path `swap` takes. Blocks on disk work and, on
    /// macOS, on `hdiutil`.
    #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
    pub(super) fn prepare(
        &self,
        download: &Path,
        offered: &str,
        listed: &Listed,
    ) -> Result<PathBuf> {
        match self {
            #[cfg(target_os = "windows")]
            Self::Setup { everyone, .. } => program::unpack(download, offered, *everyone, listed),
            #[cfg(target_os = "macos")]
            Self::Bundle(_) => unpack_bundle(download, &self.beside().context("no bundle")?),
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            Self::AppImage(_) => stage_image(download, &self.beside().context("no image")?),
            Self::Managed => anyhow::bail!("a package manager updates this copy of maple"),
        }
    }

    /// Does what [`Self::prepare`] does from a downloaded difference to the running version. After
    /// an error the whole package can still come.
    #[cfg_attr(not(target_os = "windows"), allow(unused_variables))]
    pub(super) fn prepare_difference(
        &self,
        download: &Path,
        offered: &str,
        listed: &Listed,
    ) -> Result<PathBuf> {
        match self {
            #[cfg(target_os = "windows")]
            Self::Setup { exe, .. } => program::patch(download, offered, exe, listed),
            #[cfg(target_os = "macos")]
            Self::Bundle(bundle) => {
                patch_bundle(download, bundle, &self.beside().context("no bundle")?)
            }
            _ => anyhow::bail!("this copy of maple takes whole packages only"),
        }
    }

    /// Puts a prepared update in place of the running copy and arranges for the new one to
    /// start once this process has quit, which the caller does right after. Windows asks for an
    /// administrator when Maple was installed for all users.
    pub(super) fn swap(&self, prepared: &Path) -> Result<()> {
        match self {
            #[cfg(target_os = "windows")]
            Self::Setup {
                exe,
                everyone,
                file,
            } => program::swap(prepared, exe, *everyone, *file),
            #[cfg(target_os = "macos")]
            Self::Bundle(bundle) => swap_bundle(prepared, bundle),
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            Self::AppImage(image) => swap_image(prepared, image),
            Self::Managed => anyhow::bail!("a package manager updates this copy of maple"),
        }
    }

    /// Where [`Self::prepare`] puts an update beside the running copy, which a preparation that
    /// was abandoned part way can leave behind. `None` when preparing keeps the download where it
    /// is.
    pub(super) fn beside(&self) -> Option<PathBuf> {
        match self {
            #[cfg(target_os = "macos")]
            Self::Bundle(bundle) => Some(bundle.with_file_name(".Maple.app.update")),
            #[cfg(not(any(target_os = "windows", target_os = "macos")))]
            Self::AppImage(image) => Some(image.with_file_name(".maple-update.AppImage")),
            _ => None,
        }
    }
}

/// Deletes a file or a folder with everything in it. One that is already gone, or that another
/// process still holds open, is left for a later launch to retry.
pub(super) fn discard(path: &Path) {
    let removed = match path.is_dir() {
        true => std::fs::remove_dir_all(path),
        false => std::fs::remove_file(path),
    };
    if let Err(error) = removed
        && error.kind() != std::io::ErrorKind::NotFound
    {
        log::warn!("updates: cannot delete {}: {error}", path.display());
    }
}

/// An install counts when the list of programs names the folder Maple runs from, for this user or
/// for everyone. A portable copy is in neither, and a spare version that runs is not the program.
#[cfg(target_os = "windows")]
fn detect() -> Install {
    let install = std::env::current_exe().ok().and_then(|exe| {
        if !exe.file_name()?.eq_ignore_ascii_case(install::APP.exe) {
            return None;
        }
        let folder = exe.parent()?;
        let everyone = [false, true].into_iter().find(|everyone| {
            install::installed::installed(*everyone)
                .is_some_and(|installed| install::place::same(&installed.folder, folder))
        })?;
        let file = install::place::id(&exe)?;
        Some(Install::Setup {
            exe,
            everyone,
            file,
        })
    });
    install.unwrap_or(Install::Managed)
}

/// A bundle counts when Maple runs from its own `.app` in a folder it can write to. Homebrew's,
/// one in the Nix store, one still on the disk image and one macOS translocated are left alone.
#[cfg(target_os = "macos")]
fn detect() -> Install {
    let bundle = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.parent()?.to_path_buf()))
        .filter(|bundle| {
            bundle
                .extension()
                .is_some_and(|extension| extension == "app")
        });
    let Some(bundle) = bundle else {
        return Install::Managed;
    };
    let brewed = bundle.parent() == Some(Path::new("/Applications"))
        && CASKROOMS
            .iter()
            .any(|caskroom| Path::new(caskroom).exists());
    let foreign = brewed
        || bundle.starts_with("/nix/store")
        || bundle.starts_with("/Volumes")
        || bundle.to_string_lossy().contains("/AppTranslocation/");
    match !foreign && bundle.parent().is_some_and(writable) {
        true => Install::Bundle(bundle),
        false => Install::Managed,
    }
}

/// The AppImage runtime names the image it started from in `APPIMAGE`.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn detect() -> Install {
    let image = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .filter(|image| image.is_file());
    match image {
        Some(image) if image.parent().is_some_and(writable) => Install::AppImage(image),
        _ => Install::Managed,
    }
}

#[cfg(unix)]
fn writable(folder: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt as _;

    let Ok(path) = std::ffi::CString::new(folder.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: `path` is a valid NUL-terminated string that outlives the call.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

/// Copies Maple.app off the disk image into `staged`, a hidden bundle beside the running one,
/// and deletes the image. Returns the hidden bundle.
#[cfg(target_os = "macos")]
fn unpack_bundle(image: &Path, staged: &Path) -> Result<PathBuf> {
    let mount = tempfile::tempdir().context("cannot make a mount point")?;
    run(Command::new("/usr/bin/hdiutil")
        .args([
            "attach",
            "-nobrowse",
            "-readonly",
            "-noautoopen",
            "-mountpoint",
        ])
        .arg(mount.path())
        .arg(image))
    .context("cannot open the disk image")?;

    let copied = remove(staged).and_then(|()| {
        run(Command::new("/usr/bin/ditto")
            .arg(mount.path().join("Maple.app"))
            .arg(staged))
        .context("cannot copy the new version off the disk image")
    });
    if let Err(error) = run(Command::new("/usr/bin/hdiutil")
        .args(["detach", "-quiet"])
        .arg(mount.path()))
    {
        log::warn!("updates: cannot eject the disk image: {error:#}");
    }
    copied?;
    std::fs::remove_file(image).ok();
    Ok(staged.to_path_buf())
}

/// Makes the new Maple.app out of the running `bundle` and the downloaded `difference`, which
/// goes, into `staged`, a hidden bundle beside the running one. The difference carries the hash of
/// what comes out, and Apple's seal says whether the files were laid out as they were signed.
/// Returns the hidden bundle.
#[cfg(target_os = "macos")]
fn patch_bundle(difference: &Path, bundle: &Path, staged: &Path) -> Result<PathBuf> {
    let made = remove(staged).and_then(|()| {
        let old = delta::pack(bundle).context("cannot read the running version")?;
        let file = std::fs::File::open(difference).context("cannot open the difference")?;
        let mut new = Vec::new();
        delta::apply(&old, file, &mut new).context("cannot apply the difference")?;
        delta::unpack(&new, staged).context("cannot unpack the new version")?;
        run(Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict"])
            .arg(staged))
        .context("the new version is not as it was signed")
    });
    discard(difference);
    if made.is_err() {
        discard(staged);
    }
    made.map(|()| staged.to_path_buf())
}

/// Trades the running bundle for the unpacked one, then schedules the new one to open.
#[cfg(target_os = "macos")]
fn swap_bundle(staged: &Path, bundle: &Path) -> Result<()> {
    if !staged.is_dir() {
        anyhow::bail!("the unpacked update is gone");
    }
    // The old one is under the first name after an exchange, and under the second otherwise.
    let retired = match exchange(staged, bundle) {
        Ok(()) => staged.to_path_buf(),
        Err(error) if error.raw_os_error() == Some(libc::ENOTSUP) => replace(staged, bundle)?,
        Err(error) => return Err(error).context("cannot put the new version in place"),
    };
    if let Err(error) = remove(&retired) {
        log::warn!("updates: cannot delete the old version: {error:#}");
    }
    relaunch(Command::new("/usr/bin/open").arg(bundle))
}

/// Lets two bundles change places in one step, so there is a whole Maple.app at every moment, even
/// through a power cut. Fails with `ENOTSUP` on a disk that is not APFS.
#[cfg(target_os = "macos")]
fn exchange(staged: &Path, bundle: &Path) -> std::io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;

    let staged = std::ffi::CString::new(staged.as_os_str().as_bytes())?;
    let bundle = std::ffi::CString::new(bundle.as_os_str().as_bytes())?;
    // SAFETY: both paths are valid NUL-terminated strings that outlive the call.
    match unsafe { libc::renamex_np(staged.as_ptr(), bundle.as_ptr(), libc::RENAME_SWAP) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

/// Puts `staged` in the place of `bundle` with two renames, taking the first one back when the
/// second fails. Returns where the old bundle is.
#[cfg(target_os = "macos")]
fn replace(staged: &Path, bundle: &Path) -> Result<PathBuf> {
    let retired = bundle.with_file_name(".Maple.app.old");
    remove(&retired)?;
    std::fs::rename(bundle, &retired).context("cannot move the old version aside")?;
    if let Err(error) = std::fs::rename(staged, bundle) {
        std::fs::rename(&retired, bundle).ok();
        return Err(error).context("cannot put the new version in place");
    }
    Ok(retired)
}

/// Copies the new image into `staged`, a hidden, executable file beside the old one, so the
/// later rename stays on one filesystem. Returns the hidden file.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn stage_image(download: &Path, staged: &Path) -> Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;

    std::fs::copy(download, staged).context("cannot copy the new AppImage beside the old")?;
    std::fs::remove_file(download).ok();
    std::fs::set_permissions(staged, std::fs::Permissions::from_mode(0o755))
        .context("cannot make the new AppImage executable")?;
    Ok(staged.to_path_buf())
}

/// Renames the staged image over the old one and schedules it to start. The running image
/// survives, since its file stays open under the old inode.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn swap_image(staged: &Path, image: &Path) -> Result<()> {
    std::fs::rename(staged, image).context("cannot put the new AppImage in place")?;
    let mut start = Command::new(image);
    for variable in ["APPDIR", "APPIMAGE", "ARGV0", "OWD"] {
        start.env_remove(variable);
    }
    relaunch(&mut start)
}

/// Starts `command` from a shell that first waits for this process to exit, so the new copy
/// never runs beside the old one.
#[cfg(unix)]
fn relaunch(command: &mut Command) -> Result<()> {
    let mut waiter = Command::new("/bin/sh");
    waiter
        .arg("-c")
        .arg(r#"pid=$1; shift; while kill -0 "$pid" 2>/dev/null; do sleep 0.2; done; exec "$@""#)
        .arg("sh")
        .arg(std::process::id().to_string())
        .arg(command.get_program())
        .args(command.get_args());
    for (variable, value) in command.get_envs() {
        match value {
            Some(value) => waiter.env(variable, value),
            None => waiter.env_remove(variable),
        };
    }
    waiter.spawn().context("cannot schedule the restart")?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn run(command: &mut Command) -> Result<()> {
    let output = command.output().context("cannot start the command")?;
    if !output.status.success() {
        anyhow::bail!(
            "{} exited with {}: {}",
            command.get_program().to_string_lossy(),
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_dir_all(path).or_else(|_| std::fs::remove_file(path)) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error).with_context(|| format!("cannot delete {}", path.display())),
    }
}

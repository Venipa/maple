//! `maple.exe` puts itself on the PC and takes itself off, for the command lines of `install::command`. Each of them stands
//! alone: a link or a file that somebody opens cannot bring one along. The work is done in crates/install, the windows are in
//! `views::setup`, and this is what joins them: what is found, what comes of it, and the sentences for it.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use i18n::t;
use install::command::{Program, Unpacker, line};
use install::installed::{self, Installed};
use install::settle::{self, OtherWay, Pc};
use install::{APP, VERSION, code, opening, place, remove, rights, watch};
use views::setup::{Age, For, Removal, RemovalHooks, Setup, Step, There, Trouble};

/// The unpacker, which takes the last files away behind a removal. Empty in a build that was not packed.
const SWEEPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sweeper.exe"));
const DOWNLOADS: &str = "https://github.com/Venipa/maple/releases/latest";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How often the file that is being written is looked at.
const LOOK: Duration = Duration::from_millis(50);
/// A Maple that takes longer than this to close is spoken of.
const AT_ONCE: Duration = Duration::from_millis(400);
/// Until the first frame is on the screen, for whoever waits for the window.
const DRAWN: Duration = Duration::from_millis(300);
/// Until the version before, which waited for the window, has ended and its file can go.
const SETTLED: Duration = Duration::from_secs(10);

/// What the setup, the updater or Windows wants of this program instead of a start.
pub fn asked() -> Option<Program> {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    Program::read(&args)
}

/// Does what was asked, before anything else in `main`: no settings and no instance socket, so that nobody takes this for a
/// running Maple. Returns the exit code.
pub fn run(asked: Program) -> i32 {
    // Nobody sees these work, so what goes wrong has to be in the log. A folder that this account cannot write to only means
    // that there is none. A removal keeps none: it would lie in the folder that goes.
    if !matches!(asked, Program::Window { .. } | Program::Remove { .. }) {
        crate::logging::init();
    }
    i18n::set(i18n::resolve(i18n::AUTO));
    match asked {
        Program::Window { setup, at } => window(setup, at),
        Program::Settle { all } => settle::run(all),
        Program::Remove { quiet } => take_off(quiet),
        Program::Watch(pid) => watch::run(pid, &t!("setup-went-back")),
        Program::Apply(from) => state::Updates::apply(&from),
        Program::Back => watch::back(),
    }
}

/// Tells whoever started this Maple that it is there, and later finishes what an update left for it.
pub fn opened(cx: &mut gpui::App) {
    let work = cx.background_executor().clone();
    // From the thread of the window: it only comes to this once the window is there and answers.
    cx.spawn(async move |_| {
        work.timer(DRAWN).await;
        opening::opened(APP.open);
        work.timer(SETTLED).await;
        work.spawn(async {
            if !install::being_installed()
                && let Err(error) = settle::again()
            {
                log::warn!("setup: windows does not know this version yet: {error}");
            }
        })
        .await;
    })
    .detach();
}

fn application() -> gpui::Application {
    gpui_platform::application().with_assets(crate::assets::Assets)
}

fn window(setup: PathBuf, at: Option<(i32, i32)>) -> i32 {
    let pc = Pc::real();
    let hooks = Arc::new(Hooks {
        setup,
        pc,
        stop: Mutex::default(),
    });
    let shown = Setup {
        version: VERSION.into(),
        there: there(&hooks.pc),
        mine: installed::folder(false),
        everyones: installed::folder(true),
        at,
        hooks: hooks.clone(),
    };
    let code = views::setup::install(application(), shown, code::DONE, code::NOT_ALLOWED);
    if code != code::DONE {
        hooks.pc.open_again();
    }
    code
}

/// What is here already. With one for everyone only that way is offered.
fn there(pc: &Pc) -> Option<There> {
    let [mine, everyones] = &pc.installed;
    let (
        Installed {
            folder, version, ..
        },
        whom,
    ) = match (everyones, mine) {
        (Some(found), _) => (found, For::Everyone),
        (None, Some(found)) => (found, For::Me),
        (None, None) => return None,
    };
    let is = match numbers(version).cmp(&numbers(VERSION)) {
        std::cmp::Ordering::Less => Age::Older,
        std::cmp::Ordering::Equal => Age::Same,
        std::cmp::Ordering::Greater => Age::Newer,
    };
    Some(There {
        version: version.clone(),
        whom,
        is,
        open: pc.open(false, folder),
    })
}

/// A version to compare: its numbers, with the date of a nightly after those of the release it comes from. One that cannot be
/// read is older than any.
fn numbers(version: &str) -> Vec<u64> {
    version
        .split(|sign: char| !sign.is_ascii_digit())
        .filter_map(|number| number.parse().ok())
        .collect()
}

/// The quiet way while it writes the program, for one user: what Cancel can still stop.
#[derive(Default)]
struct Stop {
    /// Asked for, and in time.
    asked: bool,
    /// The quiet way has not begun: this run looks at `asked` before it does.
    before: bool,
    child: Option<Child>,
    /// The file that grows, and the size at which it is too late.
    coming: PathBuf,
    size: u64,
    /// When one that lay there already was written: a stopped run leaves it, and the next one takes it away.
    stale: Option<SystemTime>,
    /// The new one has been seen. Gone after that, it has taken the place of the old one.
    seen: bool,
}

impl Stop {
    /// Begins to look at `coming`, which will have `size` bytes.
    fn of(coming: PathBuf, size: u64) -> Self {
        let stale = fs::metadata(&coming).and_then(|file| file.modified()).ok();
        Self {
            coming,
            size,
            stale,
            ..Self::default()
        }
    }

    /// How much of the new program is written. `None` while no file of this run is there.
    fn written(&mut self) -> Option<u64> {
        let file = fs::metadata(&self.coming).ok()?;
        if file.modified().ok() == self.stale {
            return None;
        }
        self.seen = true;
        Some(file.len())
    }

    /// From 0 to 1, for the bar.
    fn share(&mut self) -> Option<f32> {
        let size = self.size as f32;
        self.written()
            .map(|written| (written as f32 / size).min(1.0))
    }
}

struct Hooks {
    /// The setup that was started: unpacks once more, quietly, into the folder that was chosen.
    setup: PathBuf,
    pc: Pc,
    stop: Mutex<Stop>,
}

impl Hooks {
    fn stop(&self) -> MutexGuard<'_, Stop> {
        self.stop.lock().unwrap_or_else(|held| held.into_inner())
    }

    fn is_open(&self, folder: &Path) -> Trouble {
        Trouble::Open {
            others: !self.pc.open(false, folder),
        }
    }

    /// Why this way is not open, looked up before anything is closed for nothing.
    fn in_the_way(&self, all: bool, folder: &Path) -> Option<Trouble> {
        if let Some(other) = self.pc.other_way(all) {
            return Some(Trouble::OtherWay(sentence(&other)));
        }
        if !all && let Some(there) = self.pc.elsewhere(folder) {
            let there = there.display().to_string();
            return Some(Trouble::OtherWay(
                t!("setup-other-way-elsewhere", folder = there).into(),
            ));
        }
        self.pc.foreign(all, folder).then(|| {
            let folder = folder.display().to_string();
            Trouble::Failed(t!("setup-foreign", folder = folder).into())
        })
    }

    /// Whether nobody may write to the folder, so that trying again would not help.
    fn no_way_in(&self, folder: &Path) -> Option<Trouble> {
        let made = !folder.exists();
        let open = fs::create_dir_all(folder).is_ok() && place::writable(folder);
        if made {
            fs::remove_dir(folder).ok();
        }
        (!open).then(|| {
            let folder = folder.display().to_string();
            Trouble::Failed(match self.pc.installed[0].is_none() {
                true => t!("setup-not-writable-choose", folder = folder).into(),
                false => t!("setup-not-writable", folder = folder).into(),
            })
        })
    }

    /// The quiet way for this user, which [`Hooks::cancel`] can end. The exit code.
    fn for_me(&self, folder: &Path, size: u64, tell: &dyn Fn(Step)) -> Result<i32, Trouble> {
        use std::os::windows::process::CommandExt as _;

        let coming = folder.join(APP.coming);
        let made = !folder.exists();
        let quiet = Unpacker::Quiet {
            all: false,
            dir: Some(folder.to_owned()),
        };
        // Held over the start: a Cancel meanwhile waits for the process instead of being told that it is too late.
        let mut stop = self.stop();
        if stop.asked {
            return Err(Trouble::NotAllowed);
        }
        *stop = Stop::of(coming.clone(), size);
        stop.child = Some(
            Command::new(&self.setup)
                .args(quiet.words())
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(not_started)?,
        );
        drop(stop);
        loop {
            let mut stop = self.stop();
            if stop.asked {
                drop(stop);
                // A scanner may hold the half file for a moment.
                for _ in 0..40 {
                    match fs::remove_file(&coming) {
                        Err(error) if error.kind() != io::ErrorKind::NotFound => {
                            std::thread::sleep(LOOK);
                        }
                        _ => break,
                    }
                }
                if made {
                    // Only if it is empty.
                    fs::remove_dir(folder).ok();
                }
                return Err(Trouble::NotAllowed);
            }
            if let Some(Ok(Some(status))) = stop.child.as_mut().map(Child::try_wait) {
                stop.child = None;
                return Ok(status.code().unwrap_or(code::FAILED));
            }
            let share = stop.share();
            drop(stop);
            if let Some(share) = share {
                tell(Step::Copied(share));
            }
            std::thread::sleep(LOOK);
        }
    }

    /// The quiet way for everyone, once Windows was allowed to. The exit code.
    fn for_everyone(&self, folder: &Path, size: u64, tell: &dyn Fn(Step)) -> Result<i32, Trouble> {
        let quiet = Unpacker::Quiet {
            all: true,
            dir: None,
        };
        let mut grows = Stop::of(place::staging(folder).join(APP.coming), size);
        rights::run_as_administrator(&self.setup, &line(&quiet.words()), || {
            if let Some(share) = grows.share() {
                tell(Step::Copied(share));
            }
        })
        .map_err(not_started)
    }
}

impl views::setup::Hooks for Hooks {
    fn shown(&self) {
        opening::opened(&opening::of_setup());
    }

    fn install(
        &self,
        whom: For,
        folder: &Path,
        close: bool,
        desktop: bool,
        tell: &dyn Fn(Step),
    ) -> Result<(), Trouble> {
        let all = whom == For::Everyone;
        *self.stop() = Stop {
            before: true,
            ..Stop::default()
        };
        if let Some(why) = self.in_the_way(all, folder) {
            return Err(why);
        }
        if close && self.pc.open(false, folder) {
            if install::being_installed() {
                return Err(Trouble::Failed(t!("setup-at-work").into()));
            }
            let (began, mut said) = (Instant::now(), false);
            self.pc.close_open(folder, || {
                if !said && began.elapsed() > AT_ONCE {
                    said = true;
                    tell(Step::Closing);
                }
                !self.stop().asked
            });
        }
        if self.stop().asked {
            return Err(Trouble::NotAllowed);
        }
        if self.pc.open(all, folder) {
            return Err(self.is_open(folder));
        }
        tell(Step::Copied(0.0));
        // The one that runs is the one that is being written.
        let size = fs::metadata(&self.pc.exe).map_or(1, |file| file.len().max(1));
        let code = match all {
            true => self.for_everyone(folder, size, tell)?,
            false => self.for_me(folder, size, tell)?,
        };
        match code {
            code::DONE => {}
            code::OPEN => return Err(self.is_open(folder)),
            code::NOT_ALLOWED => return Err(Trouble::NotAllowed),
            code::DAMAGED => return Err(Trouble::Damaged),
            code::NO_ROOM => return Err(Trouble::Room { bytes: size }),
            _ => {
                // Seen by looking, for what the code alone cannot say. As the administrator it was written, not as this user.
                let seen = self
                    .in_the_way(all, folder)
                    .or_else(|| (!all).then(|| self.no_way_in(folder)).flatten());
                return Err(seen.unwrap_or_else(|| match code {
                    code::OTHER_WAY => Trouble::OtherWay(t!("setup-other-way").into()),
                    _ => Trouble::Failed(t!("setup-failed").into()),
                }));
            }
        }
        if desktop && let Err(error) = self.pc.on_the_desktop(folder) {
            // Maple is in, and a shortcut is made by hand in a moment.
            eprintln!("maple: cannot put a shortcut on the desktop: {error}");
        }
        tell(Step::Copied(1.0));
        Ok(())
    }

    fn cancel(&self) -> bool {
        let mut stop = self.stop();
        if stop.before {
            stop.asked = true;
            return true;
        }
        // Whole: from here on it may take the place of the old one at any moment. Gone again: it may have taken it.
        let too_late = match stop.written() {
            Some(written) => written >= stop.size,
            None => stop.seen,
        };
        if too_late {
            return false;
        }
        let Some(child) = stop.child.as_mut() else {
            return false;
        };
        // One that has ended has said how it went.
        if !matches!(child.try_wait(), Ok(None)) || child.kill().is_err() {
            return false;
        }
        child.wait().ok();
        stop.asked = true;
        true
    }

    fn open(&self, _whom: For, folder: &Path) {
        if let Err(error) = opening::start(&folder.join(APP.exe)) {
            eprintln!("maple: cannot open: {error}");
        }
    }

    fn download_page(&self) {
        // Through the shell of the user, never with the rights of an administrator.
        if let Err(error) = opening::as_the_shell(Path::new(DOWNLOADS)) {
            eprintln!("maple: cannot open the page: {error}");
        }
    }
}

fn not_started(error: io::Error) -> Trouble {
    Trouble::Failed(t!("setup-not-started", why = error.to_string()).into())
}

fn sentence(other: &OtherWay) -> String {
    match other {
        OtherWay::Everyone => t!("setup-other-way-everyone").into(),
        OtherWay::One => t!("setup-other-way-one").into(),
        OtherWay::OneIn(folder) => {
            let folder = folder.display().to_string();
            t!("setup-other-way-one-in", folder = folder).into()
        }
    }
}

/// Takes this program off the PC. The exit code. Quietly the user's data always stays.
fn take_off(quiet: bool) -> i32 {
    let pc = Pc::real();
    let all = remove::for_everyone(&pc);
    if quiet {
        return match remove::run(&pc, &[], SWEEPER) {
            Ok(()) | Err(remove::Trouble::Left(_)) => code::DONE,
            Err(remove::Trouble::Open { .. }) => code::OPEN,
            Err(remove::Trouble::NotAllowed) => code::NOT_ALLOWED,
            Err(why) => {
                eprintln!("maple: cannot be removed: {why:?}");
                code::FAILED
            }
        };
    }
    let removal = Removal {
        whom: match all {
            true => For::Everyone,
            false => For::Me,
        },
        may_delete: !all && !data().is_empty(),
        open: pc.open(false, pc.folder()),
        hooks: Arc::new(Remover { pc }),
    };
    views::setup::remove(application(), removal, code::DONE, code::NOT_ALLOWED)
}

struct Remover {
    pc: Pc,
}

impl RemovalHooks for Remover {
    fn remove(&self, delete: bool, close: bool) -> Result<(), Trouble> {
        if close {
            self.pc.close_open(self.pc.folder(), || true);
        }
        // Where the cache is stands in the settings, which go.
        let (data, moved) = match delete {
            true => (data(), moved_cache()),
            false => (vec![], None),
        };
        let done = remove::run(&self.pc, &data, SWEEPER);
        if matches!(done, Ok(()) | Err(remove::Trouble::Left(_)))
            && let Some(cache) = moved
        {
            // A folder the listener chose: only files that Maple wrote go, by their names.
            music::vault::Vault::remove_cache(&cache);
        }
        if let Err(why) = &done
            && !matches!(why, remove::Trouble::Left(_))
        {
            self.pc.open_again();
        }
        done.map_err(|why| match why {
            remove::Trouble::Open { others } => Trouble::Open { others },
            remove::Trouble::NotAllowed => Trouble::NotAllowed,
            remove::Trouble::AtWork => Trouble::Failed(t!("setup-at-work").into()),
            remove::Trouble::NotSetUp => Trouble::Failed(t!("unsetup-not-set-up").into()),
            remove::Trouble::NoSweeper => Trouble::Failed(t!("unsetup-no-sweeper").into()),
            remove::Trouble::Left(files) => {
                let files: Vec<_> = files.iter().map(|f| f.display().to_string()).collect();
                Trouble::Left(t!("unsetup-left", files = files.join(", ")).into())
            }
            remove::Trouble::Io(error) => {
                eprintln!("maple: cannot be removed: {error}");
                Trouble::Failed(t!("unsetup-failed").into())
            }
        })
    }
}

/// The user's own folders of this Maple, which go with everything in them: the local one with the sign-ins, the databases,
/// the downloaded songs, the cache, the web view and the log, and the one with the settings. Only these fixed places, never
/// a folder that somebody chose.
///
/// The key of the downloaded songs in the credentials of Windows, `maple://kept-tracks`, is no part of it and must never be
/// deleted here: every kind of Maple on the PC shares that one entry, so taking off a Maple made to try the setup would
/// make the downloads of the real one unreadable. Without downloads it is a random number that means nothing, and a later
/// Maple uses it again.
fn data() -> Vec<PathBuf> {
    // The data of another kind is not ours to take, however this was built.
    if APP.id != storage::app_dir_name() {
        return vec![];
    }
    let mut folders: Vec<PathBuf> = [
        dirs::data_local_dir(),
        dirs::cache_dir(),
        dirs::config_dir(),
    ]
    .into_iter()
    .flatten()
    .map(|root| root.join(APP.id))
    .filter(|folder| folder.is_dir())
    .collect();
    folders.dedup();
    folders
}

/// Where the settings have the cache of songs, if the listener has moved it.
fn moved_cache() -> Option<PathBuf> {
    let settings = dirs::config_dir()?
        .join(storage::app_dir_name())
        .join("settings.json");
    let settings = fs::read_to_string(settings).ok()?;
    let settings: serde_json::Value = serde_json::from_str(&settings).ok()?;
    let cache = PathBuf::from(settings.get("cache_folder")?.as_str()?);
    cache.is_absolute().then_some(cache)
}

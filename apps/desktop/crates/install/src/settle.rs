//! What Windows has to know of an installed Maple: its shortcut, its links and file types, and its entry in the list of
//! programs. Written by the program itself, where Inno Setup did it up to 1.5.0.
//!
//! A Maple that Inno put in is taken over where it is, and that can be cut off at any moment and done again:
//! 1. The new program lies beside the old one. Cut off here: the old one runs as before, and the next setup clears it away.
//! 2. It takes the place of the old one in one step. Cut off here: the new one runs, and Inno's entry still names the
//!    folder. [`again`], at the next start, does the rest for one user, the next update for everyone.
//! 3. Shortcut, links and file types are written over Inno's, which have the same names.
//! 4. Our own entry goes into the list. Its name is written last: without one Windows shows no entry.
//! 5. Only then Inno's uninstaller goes, and its entry after it. As long as that is there, step 5 is done again.
//!
//! Inno's uninstaller is never started: it would take the program, the links and the shortcuts along.

use crate::{
    APP, Fault, VERSION, close, code,
    command::{Program, line},
    installed::{Installed, UNINSTALL, folder as usual_folder, installed, known},
    opening::command,
    place::{self, is_link, same},
    reg::Root,
    shortcut,
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Programs, FOLDERID_PublicDesktop,
    SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify,
};

/// Beside the program, out of the program itself.
pub(crate) const TEXTS: [(&str, &[u8]); 2] = [
    ("LICENSE", include_bytes!("../../../COPYING")),
    ("THIRD-PARTY.md", include_bytes!("../../../THIRD-PARTY.md")),
];
/// Inno's note of the version. It would tell a new program that it is the old one.
const BUILD: &str = "maple-build.json";
const PROFILES: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList";

/// What Maple plays, as "Open with" and the default apps of Windows name it.
const TYPES: [(&str, &str); 16] = [
    ("mp3", "MP3 Audio"),
    ("flac", "FLAC Audio"),
    ("m4a", "MPEG-4 Audio"),
    (VIDEO, "MPEG-4 Audio"),
    ("aac", "AAC Audio"),
    ("ogg", "Ogg Audio"),
    ("oga", "Ogg Audio"),
    ("opus", "Opus Audio"),
    ("wav", "WAVE Audio"),
    ("aiff", "AIFF Audio"),
    ("aif", "AIFF Audio"),
    ("aifc", "AIFF-C Audio"),
    ("webm", "WebM Audio"),
    ("mka", "Matroska Audio"),
    ("wv", "WavPack Audio"),
    ("ape", "Monkey's Audio"),
];
/// Not among the default apps: most of these files are videos.
const VIDEO: &str = "mp4";

/// Why a setup for this user, or for everyone, is not possible beside the one that is there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OtherWay {
    /// It is set up for everyone.
    Everyone,
    /// It is set up for one user: this one, or one who is signed in.
    One,
    /// It is set up for a user who is not signed in, in this folder.
    OneIn(PathBuf),
}

/// What setup and removal need to know of this PC.
pub struct Pc {
    /// This program.
    pub exe: PathBuf,
    /// The programs of the Start menu: the user's, everyone's.
    pub menu: [PathBuf; 2],
    /// The desktop: the user's, everyone's.
    pub desktop: [PathBuf; 2],
    /// What is set up: for this user, for everyone.
    pub installed: [Option<Installed>; 2],
    /// Where the one for everyone is or goes.
    pub everyones: PathBuf,
    /// Where a new one for everyone is before that, see `place`.
    pub staging: PathBuf,
    /// The program that was asked to close, and who asks it.
    closed: Mutex<Option<(PathBuf, JoinHandle<()>)>>,
}

impl Pc {
    pub fn real() -> Pc {
        let everyones = usual_folder(true);
        Pc {
            exe: std::env::current_exe().unwrap_or_default(),
            menu: [known(&FOLDERID_Programs), known(&FOLDERID_CommonPrograms)],
            desktop: [known(&FOLDERID_Desktop), known(&FOLDERID_PublicDesktop)],
            installed: [false, true].map(installed),
            staging: place::staging(&everyones),
            everyones,
            closed: Mutex::default(),
        }
    }

    /// The folder this program runs from.
    pub fn folder(&self) -> &Path {
        self.exe.parent().unwrap_or_else(|| Path::new(""))
    }

    /// Whether an entry in the list of programs, ours or Inno's, names the folder.
    pub fn names_folder(&self, all: bool, folder: &Path) -> bool {
        [
            (APP.name, "InstallLocation"),
            (APP.inno, "Inno Setup: App Path"),
            (APP.inno, "InstallLocation"),
        ]
        .into_iter()
        .filter_map(|(id, value)| root(all).text(&format!(r"{UNINSTALL}\{id}"), value))
        .any(|named| same(Path::new(&named), folder))
    }

    /// Whether a Maple that counts runs from `folder`. For one user, the one of another user is none of our business.
    pub fn open(&self, all: bool, folder: &Path) -> bool {
        close::runs_here(folder) || (all && close::runs_elsewhere(folder))
    }

    /// Closes the Maple of this session that runs from `folder`, as Windows would: it saves and ends by itself, or stays
    /// open. `waits` is asked all the time, and once it says false nobody waits any more.
    pub fn close_open(&self, folder: &Path, mut waits: impl FnMut() -> bool) {
        // While another setup works, this one goes nowhere.
        if !close::runs_here(folder) || crate::being_installed() {
            return;
        }
        let program = folder.join(APP.exe);
        let asked = program.clone();
        let asks = std::thread::spawn(move || close::close(&asked));
        while !asks.is_finished() && waits() {
            std::thread::sleep(Duration::from_millis(50));
        }
        *self.closed.lock().unwrap_or_else(|e| e.into_inner()) = Some((program, asks));
    }

    /// What it was closed for was given up: it opens again.
    pub fn open_again(&self) {
        let closed = self.closed.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some((program, asks)) = closed else {
            return;
        };
        // Given up early: it is still being asked, and has to hear how that ends.
        let _ = asks.join();
        // One that stayed open needs no second one.
        if !close::runs()
            && let Err(e) = crate::opening::start(&program)
        {
            log::warn!("install: {} could not be opened: {e}", APP.name);
        }
    }

    /// Why this way is not open: it is set up the other way. Never for one user and for everyone at once, but where Inno
    /// allowed that, each of the two goes on getting its updates.
    pub fn other_way(&self, all: bool) -> Option<OtherWay> {
        let [mine, everyones] = &self.installed;
        if self.installed[usize::from(all)].is_some() {
            return None;
        }
        if !all {
            return everyones.as_ref().map(|_| OtherWay::Everyone);
        }
        // The administrator may be another person than the user: all who are signed in count.
        let users = Root::users();
        let signed_in = users.below("").into_iter().any(|user| {
            [APP.name, APP.inno]
                .iter()
                .any(|id| users.has(&format!(r"{user}\{UNINSTALL}\{id}")))
        });
        if mine.is_some() || signed_in {
            return Some(OtherWay::One);
        }
        // The registry of the others is not loaded: the usual folder of the program tells.
        let machine = Root::machine();
        machine.below(PROFILES).into_iter().find_map(|user| {
            let home = machine.text(&format!(r"{PROFILES}\{user}"), "ProfileImagePath")?;
            let there = Path::new(&home)
                .join(r"AppData\Local\Programs")
                .join(APP.name);
            there
                .join(APP.exe)
                .is_file()
                .then_some(OtherWay::OneIn(there))
        })
    }

    /// Whether a program lies in the folder that no entry names. Not so in the folder that is ours anyway.
    pub fn foreign(&self, all: bool, folder: &Path) -> bool {
        folder.join(APP.exe).exists()
            && !self.names_folder(all, folder)
            && !same(folder, &usual_folder(all))
    }

    /// Where this user has it already, if that is not `folder`. The program there would stay for good once the entry
    /// names another folder.
    pub fn elsewhere(&self, folder: &Path) -> Option<&Path> {
        let there = &self.installed[0].as_ref()?.folder;
        (!same(&place::full(there), &place::full(folder))).then_some(there)
    }

    fn is(&self, name: &str) -> bool {
        self.exe
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
    }

    /// As the coming one: takes the place of the program that is there and tells Windows. As the program itself, or as
    /// a copy of what is in its place already, after an update for everyone: only tells Windows. The error is a code.
    fn settle(&self, all: bool) -> Result<(), i32> {
        let failed = |e: io::Error| {
            log::warn!("install: {e}");
            match Fault::from(e) {
                Fault::Room => code::NO_ROOM,
                _ => code::FAILED,
            }
        };
        let here = self.folder();
        if self.is(APP.exe) {
            return match self.names_folder(all, here) {
                true => self.tell_windows(all, here).map_err(failed),
                false => Err(code::FAILED),
            };
        }
        if !self.is(APP.coming) {
            return Err(code::FAILED);
        }
        let folder = match all {
            true => self.everyones.as_path(),
            false => here,
        };
        let program = folder.join(APP.exe);
        let brought = !same(here, folder);
        if all {
            // As administrator only from where nobody else can write, and never through a link of somebody else.
            let through = brought && folder.ancestors().any(is_link);
            if !same(here, &self.staging) || through || !place::writable(here) {
                return Err(code::NOT_ALLOWED);
            }
            if brought && same_bytes(&self.exe, &program) {
                self.tell_windows(all, folder).map_err(failed)?;
                // What a setup that was cut off left. After an update the version before still runs, and stays.
                place::tidy(&program);
                return Ok(());
            }
        }
        if self.open(all, folder) {
            return Err(code::OPEN);
        }
        if self.other_way(all).is_some() || (!all && self.elsewhere(folder).is_some()) {
            return Err(code::OTHER_WAY);
        }
        if self.foreign(all, folder) {
            return Err(code::FAILED);
        }
        if brought {
            let coming = folder.join(APP.coming);
            fs::create_dir_all(folder)
                .and_then(|()| gone(&coming))
                .and_then(|()| fs::copy(&self.exe, &coming))
                .inspect_err(|_| _ = fs::remove_file(&coming))
                .map_err(failed)?;
        }
        // The one whose name the spare gets.
        let there = program.exists().then(|| {
            let known = self.installed[usize::from(all)]
                .as_ref()
                .filter(|i| same(&i.folder, folder) && APP.is_spare(&APP.spare(&i.version)));
            known.map_or("0", |i| i.version.as_str())
        });
        let key = format!(r"{UNINSTALL}\{}", APP.name);
        // Said before the program is there, so that a stop right after it is known as ours. Windows does not show it yet.
        if there.is_none() {
            root(all)
                .set(&key, "InstallLocation", &folder.to_string_lossy())
                .map_err(failed)?;
        }
        gone(&folder.join(BUILD))
            .and_then(|()| place::put(&program, there))
            .map_err(|e| {
                if brought {
                    let _ = fs::remove_file(folder.join(APP.coming));
                }
                if there.is_none() {
                    let _ = root(all).delete(&key);
                }
                failed(e)
            })?;
        self.tell_windows(all, folder).map_err(failed)?;
        // Nobody waits for the window of this one, so nobody needs the version before.
        place::tidy(&program);
        Ok(())
    }

    /// What comes after the program is in its place in `folder`. All of it can be written again and again.
    pub(crate) fn tell_windows(&self, all: bool, folder: &Path) -> io::Result<()> {
        let program = folder.join(APP.exe);
        let root = root(all);
        // Maple works without these, and the next version writes them again: one that somebody holds stops nothing.
        for (name, text) in TEXTS {
            let file = folder.join(name);
            if let Err(e) = gone(&file).and_then(|()| new_file(&file, text)) {
                log::warn!("install: {name} could not be written: {e}");
            }
        }
        gone(&folder.join(BUILD))?;
        let menu = self.menu[usize::from(all)].join(link_name());
        if let Err(e) = shortcut::make(&menu, &program) {
            log::warn!("install: the shortcut could not be written: {e}");
        }
        for [key, name, data] in registration(&program.to_string_lossy()) {
            root.set(&key, &name, &data)?;
        }
        associations_changed();
        entry(root, folder)?;
        // Only now that our own entry is there.
        self.take_over(all, folder)
    }

    /// Takes Inno's uninstaller out of `folder` and its entry out of the list.
    fn take_over(&self, all: bool, folder: &Path) -> io::Result<()> {
        let (root, key) = (root(all), format!(r"{UNINSTALL}\{}", APP.inno));
        if !root.has(&key) {
            return Ok(());
        }
        let named = root.text(&key, "UninstallString").unwrap_or_default();
        let mut held = false;
        for file in inno_files(folder, &named) {
            if gone(&file).is_err() {
                // An administrator may let Windows do it. Else it is tried again at the next start.
                held |= !all || place::at_restart(&file).is_err();
            }
        }
        match held {
            false => root.delete(&key),
            // Out of sight meanwhile: that uninstaller must not run any more.
            true => root.set_number(&key, "SystemComponent", 1),
        }
    }

    /// Puts a shortcut to the Maple in `folder` on the desktop of this user.
    pub fn on_the_desktop(&self, folder: &Path) -> io::Result<()> {
        shortcut::make(&self.desktop[0].join(link_name()), &folder.join(APP.exe))
    }

    /// See [`again`].
    fn renew(&self) -> io::Result<()> {
        let folder = self.folder();
        if !self.is(APP.exe) || !self.names_folder(false, folder) {
            return Ok(());
        }
        // Not while this process puts an update beside the program.
        let _files = place::files();
        place::tidy(&self.exe);
        let user = Root::user();
        let version = user.text(&format!(r"{UNINSTALL}\{}", APP.name), "DisplayVersion");
        let inno = user.has(&format!(r"{UNINSTALL}\{}", APP.inno));
        match inno || version.as_deref() != Some(VERSION) {
            true => self.tell_windows(false, folder),
            false => Ok(()),
        }
    }
}

/// The hive an installation writes to.
pub(crate) fn root(all: bool) -> Root {
    match all {
        true => Root::machine(),
        false => Root::user(),
    }
}

/// The file name of the shortcuts, the same as Inno's.
pub(crate) fn link_name() -> String {
    format!("{}.lnk", APP.name)
}

/// Deletes a file; one that is not there is fine. A scanner may hold it for a moment.
pub(crate) fn gone(file: &Path) -> io::Result<()> {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        match fs::remove_file(file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(100)),
            done => return done,
        }
    }
}

/// Never writes through a link that somebody put there: the file must be a new one.
fn new_file(file: &Path, text: &[u8]) -> io::Result<()> {
    io::Write::write_all(&mut fs::File::create_new(file)?, text)
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    let size = |f: &Path| fs::metadata(f).map(|m| m.len()).ok();
    size(a).is_some() && size(a) == size(b) && fs::read(a).ok() == fs::read(b).ok()
}

/// `unins000.exe`, `.dat`, `.msg` in `folder`, with the number that Inno's entry of ours names as its uninstaller: another
/// program that Inno set up into the same folder has another number.
fn inno_files(folder: &Path, uninstaller: &str) -> Vec<PathBuf> {
    let stem = Path::new(uninstaller.trim_matches('"'))
        .file_stem()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let number = stem.strip_prefix("unins");
    if !number.is_some_and(|n| n.len() == 3 && n.bytes().all(|b| b.is_ascii_digit())) {
        return vec![];
    }
    ["exe", "dat", "msg"]
        .map(|end| folder.join(format!("{stem}.{end}")))
        .into()
}

/// The key of a file type of ours.
pub(crate) fn class_of(ending: &str) -> String {
    format!(r"Software\Classes\{}.{ending}", APP.class)
}

pub(crate) fn endings() -> impl Iterator<Item = &'static str> {
    TYPES.iter().map(|(ending, _)| *ending)
}

/// Key, name and text of each value: Maple under "Open with" and among the default apps, without becoming the default
/// one, and its own links. `MultiSelectModel` lets Explorer open many files with one start.
fn registration(exe: &str) -> Vec<[String; 3]> {
    let mut all: Vec<[String; 3]> = vec![];
    let mut add = |key: &str, name: &str, data: &str| all.push([key, name, data].map(String::from));
    let (icon, open) = (format!("{exe},0"), format!("\"{exe}\" \"%1\""));
    let capabilities = format!(r"Software\{}\Capabilities", APP.class);
    add(&capabilities, "ApplicationName", APP.name);
    add(
        &capabilities,
        "ApplicationDescription",
        "A native, familiar music streaming client",
    );
    add(&capabilities, "ApplicationIcon", &icon);
    add(r"Software\RegisteredApplications", APP.name, &capabilities);
    let program = format!(r"Software\Classes\Applications\{}", APP.exe);
    add(&program, "FriendlyAppName", APP.name);
    add(&program, "MultiSelectModel", "Player");
    add(&format!(r"{program}\shell\open\command"), "", &open);
    for (ending, says) in TYPES {
        let (class, dot) = (class_of(ending), format!(".{ending}"));
        let id = format!("{}{dot}", APP.class);
        add(&format!(r"Software\Classes\{dot}\OpenWithProgids"), &id, "");
        add(&class, "", says);
        add(&class, "MultiSelectModel", "Player");
        add(&format!(r"{class}\DefaultIcon"), "", &icon);
        add(&format!(r"{class}\shell\open\command"), "", &open);
        add(&format!(r"{program}\SupportedTypes"), &dot, "");
        if ending != VIDEO {
            add(&format!(r"{capabilities}\FileAssociations"), &dot, &id);
        }
    }
    let link = format!(r"Software\Classes\{}", APP.id);
    add(&link, "", &format!("URL:{} Link", APP.name));
    add(&link, "URL Protocol", "");
    add(&format!(r"{link}\DefaultIcon"), "", &icon);
    add(&format!(r"{link}\shell\open\command"), "", &open);
    all
}

/// The entry in the list of programs.
fn entry(root: Root, folder: &Path) -> io::Result<()> {
    let key = format!(r"{UNINSTALL}\{}", APP.name);
    let program = folder.join(APP.exe);
    let size: u64 = TEXTS
        .iter()
        .map(|(name, _)| *name)
        .chain([APP.exe])
        .filter_map(|f| fs::metadata(folder.join(f)).ok())
        .map(|m| m.len())
        .sum();
    let program = program.to_string_lossy();
    let remove = |quiet| {
        let words = line(&Program::Remove { quiet }.words());
        format!("\"{program}\" {}", words.to_string_lossy())
    };
    for (name, value) in [
        ("DisplayVersion", VERSION),
        ("Publisher", "Maple"),
        ("DisplayIcon", &program),
        ("InstallLocation", &folder.to_string_lossy()),
        ("UninstallString", &remove(false)),
        ("QuietUninstallString", &remove(true)),
    ] {
        root.set(&key, name, value)?;
    }
    root.set_number(&key, "EstimatedSize", size.div_ceil(1024) as u32)?;
    root.set_number(&key, "NoModify", 1)?;
    root.set_number(&key, "NoRepair", 1)?;
    // Last: Windows lists no entry without it.
    root.set(&key, "DisplayName", APP.name)
}

/// Tells Windows that the file and link types changed.
pub(crate) fn associations_changed() {
    // SAFETY: this event takes no items.
    unsafe {
        SHChangeNotify(
            SHCNE_ASSOCCHANGED as i32,
            SHCNF_IDLIST,
            std::ptr::null(),
            std::ptr::null(),
        )
    };
}

/// `--settle`: see [`bring`].
pub fn run(all: bool) -> i32 {
    Pc::real().settle(all).err().unwrap_or(code::DONE)
}

/// Set up for one user: the version before goes, and the entries follow the version that runs, where they are of another one
/// or still Inno's. For everyone nothing can be done without an administrator: the next update does it. Not while a setup is
/// at work.
pub fn again() -> io::Result<()> {
    Pc::real().renew()
}

/// Puts a program into `folder` and lets it settle there; its exit code. `folder` is `installed::folder(true)` for everyone,
/// and this process then has to be an administrator's. `fill` writes the whole, checked program to the path it is given,
/// which only administrators can change where it is for everyone (see `place`). Whatever fails, nothing of it stays.
pub fn bring(all: bool, folder: &Path, fill: impl FnOnce(&Path) -> Result<(), Fault>) -> i32 {
    let first = match all {
        true => place::staging(folder),
        false => folder.to_owned(),
    };
    let (coming, made) = (first.join(APP.coming), !first.is_dir());
    let said = fs::create_dir_all(&first)
        // One that a stopped run left behind.
        .and_then(|()| gone(&coming))
        .map_err(Fault::from)
        .and_then(|()| fill(&coming))
        .map(|()| settled(&coming, all))
        .unwrap_or_else(|fault| match fault {
            Fault::Damaged => code::DAMAGED,
            Fault::Room => code::NO_ROOM,
            Fault::Stopped => code::NOT_ALLOWED,
            Fault::Io(e) => {
                log::warn!("install: {e}");
                code::FAILED
            }
        });
    if said != code::DONE || !same(&first, folder) {
        let _ = gone(&coming);
        if made {
            // Only if it is empty.
            let _ = fs::remove_dir(&first);
        }
    }
    said
}

/// Lets `program` do its `--settle` and waits for it.
fn settled(program: &Path, all: bool) -> i32 {
    command(program)
        .args(Program::Settle { all }.words())
        .status()
        .ok()
        .and_then(|status| status.code())
        .unwrap_or(code::FAILED)
}

/// After an update for everyone put `new` in the place of `exe`, as administrator: the new version tells Windows about
/// itself, started from where nobody else could change it. Whether that worked.
pub fn tell_for_everyone(exe: &Path, new: &[u8]) -> bool {
    let folder = exe.parent().unwrap_or_else(|| Path::new(""));
    match place::guarded(folder) {
        true => settled(exe, true) == code::DONE,
        false => {
            let fill = |to: &Path| new_file(to, new).map_err(Fault::from);
            bring(true, folder, fill) == code::DONE
        }
    }
}

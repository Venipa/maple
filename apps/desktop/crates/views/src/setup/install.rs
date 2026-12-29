//! The window that puts Maple on the PC: one window whose pages are swapped, sized to each.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Component, Path, PathBuf, Prefix};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    Application, Context, Entity, FocusHandle, PathPromptOptions, Pixels, SharedString, Size, Task,
    Window, div, px, relative, size,
};
use i18n::t;
use ui::{ActiveTheme as _, Brand, Button, Scrollbar, Scroller, Text};

use super::window::{
    self, GAP, HELD, INSTALLING, MARK, MARK_SMALL, Pages, SMALL, WIDTH, edge_button, header,
    main_button,
};
use super::{Age, For, Hooks, Setup, Step, There, Trouble};

const BAR: Pixels = px(4.);
const MEGABYTE: u64 = 1024 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Page {
    /// The first page: a new installation, or what to do about the Maple that is there.
    Ask,
    /// For whom and into which folder.
    Where,
    /// Copying, then opening.
    Work,
    Trouble(Trouble),
}

/// What a button of a small window does.
#[derive(Clone, Copy)]
enum Act {
    Quit,
    /// `close`: the window said that Maple closes for this.
    Install {
        close: bool,
    },
    OnlyForMe,
    OpenMaple,
    Download,
}

/// A small window: what is in the way, and the one or two ways on.
struct Small {
    title: SharedString,
    line: SharedString,
    away: (SharedString, Act),
    on: Option<(SharedString, Act)>,
}

enum News {
    Step(Step),
    Installed(Result<(), Trouble>),
    Opened,
    /// What `cancel` said: `false`, too late.
    Cancel(bool),
    Downloading,
}

struct Install {
    version: String,
    there: Option<There>,
    mine: PathBuf,
    /// The folder the program proposed for one user, which alone is shortened.
    usual: PathBuf,
    everyones: PathBuf,
    hooks: Arc<dyn Hooks>,
    page: Page,
    whom: For,
    desktop: bool,
    /// The chosen folder was on a network drive.
    refused: bool,
    /// From 0 to 1.
    copied: f32,
    /// It waits for the open Maple to close.
    closing: bool,
    /// Maple is in: all that is left is to open it.
    installed: bool,
    /// The running installation was told that Maple may be closed.
    close: bool,
    cancelling: bool,
    /// `cancel` said no.
    too_late: bool,
    /// The close button cancelled: the window goes once the installation has stopped.
    leaving: bool,
    /// When Cancel took the place of Install, or Install that of Cancel.
    turned: Option<Instant>,
    /// Maple or the download page is being opened, after which the window goes.
    going: bool,
    /// Set once Maple is in, for the exit code.
    done: Arc<AtomicBool>,
    work: Option<Task<()>>,
    aside: Option<Task<()>>,
    focus: FocusHandle,
    face: SharedString,
    words: Entity<Scrollbar>,
}

/// Shows the window that installs until it is done or closed. The exit code: `done` after an
/// installation, else `not_allowed`, with nothing installed. `app` carries Maple's asset source.
pub fn install(app: Application, setup: Setup, done: i32, not_allowed: i32) -> i32 {
    let installed = Arc::new(AtomicBool::new(false));
    let (hooks, out, at) = (setup.hooks.clone(), installed.clone(), setup.at);
    let first = match setup.there {
        Some(_) => SMALL,
        None => size(px(WIDTH), px(INSTALLING)),
    };
    window::run(
        app,
        first,
        at,
        move |window, cx| Install::new(setup, out, window, cx),
        move || hooks.shown(),
    );
    match installed.load(Ordering::SeqCst) {
        true => done,
        false => not_allowed,
    }
}

impl Install {
    fn new(
        setup: Setup,
        done: Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            version: setup.version,
            whom: setup.there.as_ref().map_or(For::Me, |there| there.whom),
            there: setup.there,
            usual: setup.mine.clone(),
            mine: setup.mine,
            everyones: setup.everyones,
            hooks: setup.hooks,
            page: Page::Ask,
            desktop: true,
            refused: false,
            copied: 0.,
            closing: false,
            installed: false,
            close: false,
            cancelling: false,
            too_late: false,
            leaving: false,
            turned: None,
            going: false,
            done,
            work: None,
            aside: None,
            focus,
            face: window::face(cx),
            words: cx.new(|_| Scrollbar::inset()),
        }
    }

    fn folder(&self) -> &Path {
        match self.whom {
            For::Me => &self.mine,
            For::Everyone => &self.everyones,
        }
    }

    fn size(&self) -> Size<Pixels> {
        let large = match self.page {
            Page::Ask => self.there.is_none(),
            Page::Where | Page::Work => true,
            Page::Trouble(_) => false,
        };
        match large {
            true => size(px(WIDTH), px(INSTALLING)),
            false => SMALL,
        }
    }

    fn turn(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        window.resize(self.size());
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Whether a button that has just taken another one's place still ignores a press.
    fn held(&self) -> bool {
        self.turned.is_some_and(|at| at.elapsed() < HELD)
    }

    fn cancellable(&self) -> bool {
        self.page == Page::Work
            && self.whom == For::Me
            && !self.installed
            && self.copied < 1.
            && !self.too_late
    }

    fn start(&mut self, close: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Work || self.held() {
            return;
        }
        self.close = close;
        (self.copied, self.closing, self.installed) = (0., false, false);
        (self.cancelling, self.too_late, self.leaving) = (false, false, false);
        self.turned = Some(Instant::now());
        let (hooks, whom) = (self.hooks.clone(), self.whom);
        let folder = self.folder().to_owned();
        // Only a first installation shows the box, and nothing else touches the shortcuts.
        let desktop = self.desktop && self.there.is_none();
        self.work = Some(window::off_thread(
            move |tell| {
                let step = |step| tell(News::Step(step));
                // A panic ends in words, never in a bar that stands for good.
                let result = catch_unwind(AssertUnwindSafe(|| {
                    hooks.install(whom, &folder, close, desktop, &step)
                }))
                .unwrap_or_else(|_| Err(Trouble::Failed(t!("setup-stopped").into())));
                let done = result.is_ok();
                tell(News::Installed(result));
                if done {
                    hooks.open(whom, &folder);
                    tell(News::Opened);
                }
            },
            Self::hear,
            window,
            cx,
        ));
        self.turn(Page::Work, window, cx);
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.cancellable() || self.cancelling {
            return;
        }
        self.cancelling = true;
        let hooks = self.hooks.clone();
        self.aside = Some(window::off_thread(
            move |tell| tell(News::Cancel(hooks.cancel())),
            Self::hear,
            window,
            cx,
        ));
        cx.notify();
    }

    fn hear(&mut self, news: News, window: &mut Window, cx: &mut Context<Self>) {
        match news {
            News::Step(Step::Closing) => self.closing = true,
            // Never back.
            News::Step(Step::Copied(at)) => {
                self.closing = false;
                self.copied = self.copied.max(at.clamp(0., 1.));
            }
            News::Installed(Ok(())) => {
                self.done.store(true, Ordering::SeqCst);
                (self.installed, self.copied) = (true, 1.);
            }
            News::Installed(Err(why)) => {
                // Windows' own question for an administrator, answered with no, is a page of its
                // own only when it was for everyone.
                let stopped =
                    self.cancelling || (why == Trouble::NotAllowed && self.whom == For::Me);
                if self.cancelling {
                    self.turned = Some(Instant::now());
                }
                let leaving = self.leaving && stopped;
                (self.cancelling, self.leaving) = (false, false);
                match (leaving, stopped) {
                    (true, _) => cx.quit(),
                    (false, true) => self.turn(Page::Ask, window, cx),
                    (false, false) => self.turn(Page::Trouble(why), window, cx),
                }
            }
            News::Cancel(true) => {}
            News::Cancel(false) => {
                (self.too_late, self.cancelling, self.leaving) = (true, false, false);
            }
            News::Opened | News::Downloading => cx.quit(),
        }
    }

    fn act(&mut self, act: Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::Quit => cx.quit(),
            Act::Install { close } => self.start(close, window, cx),
            Act::OnlyForMe => {
                self.whom = For::Me;
                self.start(false, window, cx);
            }
            Act::OpenMaple => {
                let (hooks, whom) = (self.hooks.clone(), self.whom);
                let folder = self.folder().to_owned();
                self.go(
                    move |tell| {
                        hooks.open(whom, &folder);
                        tell(News::Opened);
                    },
                    window,
                    cx,
                );
            }
            // The window goes only once the page is asked for, or the thread may die with it.
            Act::Download => {
                let hooks = self.hooks.clone();
                self.go(
                    move |tell| {
                        hooks.download_page();
                        tell(News::Downloading);
                    },
                    window,
                    cx,
                );
            }
        }
    }

    /// Runs the last thing this window does, once: a second press would open it twice.
    fn go(
        &mut self,
        job: impl FnOnce(&dyn Fn(News)) + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if std::mem::replace(&mut self.going, true) {
            return;
        }
        self.aside = Some(window::off_thread(job, Self::hear, window, cx));
    }

    /// Opens the system's folder dialog for the folder of one user.
    fn browse(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t!("setup-choose-folder")),
        });
        self.aside = Some(cx.spawn_in(window, async move |this, cx| {
            let folder = match picked.await {
                Ok(Ok(folders)) => folders.and_then(|folders| folders.into_iter().next()),
                Ok(Err(error)) => {
                    log::warn!("setup: cannot ask for a folder: {error:#}");
                    None
                }
                Err(_) => None,
            };
            let Some(folder) = folder else {
                return;
            };
            this.update(cx, |this, cx| {
                this.whom = For::Me;
                this.refused = on_network(&folder);
                if !this.refused {
                    let name = this.usual.file_name().unwrap_or_default();
                    this.mine = program_folder(folder, Path::new(name));
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// What the small window says, or `None` on the large pages.
    fn small(&self) -> Option<Small> {
        match &self.page {
            Page::Ask => self.there.as_ref().map(|there| self.over(there)),
            Page::Trouble(why) => Some(self.trouble(why)),
            Page::Where | Page::Work => None,
        }
    }

    /// The first page over a Maple that is there.
    fn over(&self, there: &There) -> Small {
        let old = there.version.as_str();
        let new = self.version.as_str();
        if there.is == Age::Newer {
            return Small {
                title: t!("setup-newer-title"),
                line: t!("setup-newer", old = old, new = new),
                away: (
                    t!("setup-install-version", version = new),
                    Act::Install { close: false },
                ),
                on: Some((t!("setup-open-maple"), Act::OpenMaple)),
            };
        }
        let button = match there.is {
            Age::Same => t!("setup-install-again"),
            Age::Older | Age::Newer => t!("setup-update"),
        };
        let (title, line) = match (there.open, there.is) {
            (true, _) => (t!("setup-open-title"), t!("setup-open")),
            (false, Age::Same) => (t!("setup-same-title"), t!("setup-same", version = new)),
            (false, _) if old.is_empty() => (
                t!("setup-older-title"),
                t!("setup-older-unknown", new = new),
            ),
            (false, _) => (
                t!("setup-older-title"),
                t!("setup-newer", old = old, new = new),
            ),
        };
        Small {
            title,
            line,
            away: (t!("common-cancel"), Act::Quit),
            on: Some((button, Act::Install { close: there.open })),
        }
    }

    fn trouble(&self, why: &Trouble) -> Small {
        let again = || Some((t!("setup-try-again"), Act::Install { close: self.close }));
        let quit = || (t!("setup-close"), Act::Quit);
        let (title, line, away, on) = match why {
            Trouble::Open { others: false } => (
                t!("setup-open-title"),
                t!("setup-open"),
                (t!("common-cancel"), Act::Quit),
                Some((
                    match self.there {
                        Some(_) => t!("setup-update"),
                        None => t!("setup-install"),
                    },
                    Act::Install { close: true },
                )),
            ),
            Trouble::Open { others: true } => {
                (t!("setup-open-title"), t!("setup-others"), quit(), again())
            }
            Trouble::OtherWay(what) => (
                t!("setup-other-way-title"),
                what.clone().into(),
                quit(),
                None,
            ),
            Trouble::NotAllowed => {
                // A Maple for everyone stays for everyone: a second one beside it helps nobody.
                let away = match self.there {
                    Some(_) => quit(),
                    None => (t!("setup-only-for-me"), Act::OnlyForMe),
                };
                (
                    t!("setup-not-allowed-title"),
                    t!("setup-not-allowed"),
                    away,
                    again(),
                )
            }
            Trouble::Damaged => (
                t!("setup-damaged-title"),
                t!("setup-damaged"),
                quit(),
                Some((t!("setup-download-again"), Act::Download)),
            ),
            Trouble::Room { bytes } => {
                let size = bytes.div_ceil(MEGABYTE);
                let line = match drive(self.folder()) {
                    Some(drive) => t!("setup-room", size = size, drive = drive.to_string()),
                    None => t!("setup-room-there", size = size),
                };
                (t!("setup-room-title"), line, quit(), again())
            }
            Trouble::Failed(what) | Trouble::Left(what) => (
                t!("setup-failed-title"),
                what.clone().into(),
                quit(),
                again(),
            ),
        };
        Small {
            title,
            line,
            away,
            on,
        }
    }

    fn small_page(&self, small: Small, cx: &mut Context<Self>) -> impl IntoElement {
        let (away, away_act) = small.away;
        let away = edge_button("setup-away", away, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.act(away_act, window, cx)));
        let on = small.on.map(|(label, act)| {
            main_button(
                "setup-on",
                label,
                cx.listener(move |this, _, window, cx| this.act(act, window, cx)),
                cx,
            )
        });
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(GAP)
            // The one place a long sentence of the system can end up.
            .child(div().flex_1().min_h_0().flex().flex_col().child(
                Scroller::new("setup-words", &self.words).child(header(
                    MARK_SMALL,
                    small.title,
                    small.line,
                    cx,
                )),
            ))
            .child(foot().justify_end().child(away).children(on))
    }

    fn ask_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let brand = Brand::of(cx.theme());
        let (whom, folder) = match self.whom {
            For::Me => (t!("setup-for-me"), said(&self.mine, &self.usual)),
            For::Everyone => (t!("setup-for-everyone"), short(&self.everyones)),
        };
        let desktop = self.desktop;
        page(header(MARK, t!("setup-title"), t!("login-tagline"), cx))
            .child(
                div()
                    .id("setup-where")
                    .role(Role::Status)
                    .aria_label(format!("{whom} · {folder}"))
                    .flex()
                    .mb(px(10.))
                    .text_color(brand.detail)
                    .child(div().text_color(brand.outline_text).child(whom))
                    .child(" · ")
                    .child(div().flex_1().min_w_0().truncate().child(folder)),
            )
            .child(
                foot()
                    .child(
                        window::check("setup-desktop", desktop, t!("setup-desktop-shortcut"), cx)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.desktop = !desktop;
                                cx.notify();
                            })),
                    )
                    .child(div().flex_1())
                    .child(
                        brand
                            .quiet(Button::new("setup-change").label(t!("setup-change")))
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.turn(Page::Where, window, cx)
                            })),
                    )
                    .child(main_button(
                        "setup-install",
                        t!("setup-install"),
                        cx.listener(|this, _, window, cx| this.start(false, window, cx)),
                        cx,
                    )),
            )
    }

    fn where_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let brand = Brand::of(cx.theme());
        let mine = match self.refused {
            true => t!("setup-folder-network"),
            false => said(&self.mine, &self.usual),
        };
        let everyones = t!(
            "setup-everyone-detail",
            folder = short(&self.everyones).to_string()
        );
        let browse = brand
            .outlined(
                Button::new("setup-browse")
                    .label(t!("setup-browse"))
                    .outline(),
            )
            .small()
            .on_click(cx.listener(|this, _, window, cx| this.browse(window, cx)));
        div()
            .flex_1()
            .flex()
            .flex_col()
            .child(window::heading(t!("setup-where-title"), Text::Large, cx))
            .child(
                div()
                    .id("setup-ways")
                    .role(Role::RadioGroup)
                    .aria_label(t!("setup-where-title"))
                    .child(
                        window::choice(
                            "setup-only-me",
                            self.whom == For::Me,
                            t!("setup-only-me"),
                            mine,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.whom = For::Me;
                            cx.notify();
                        }))
                        .child(browse),
                    )
                    .child(
                        window::choice(
                            "setup-everyone",
                            self.whom == For::Everyone,
                            t!("setup-everyone"),
                            everyones,
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.whom = For::Everyone;
                            cx.notify();
                        })),
                    ),
            )
            .child(window::gap())
            .child(foot().justify_end().child(main_button(
                "setup-done",
                t!("setup-done"),
                cx.listener(|this, _, window, cx| this.turn(Page::Ask, window, cx)),
                cx,
            )))
    }

    fn work_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let brand = Brand::of(cx.theme());
        if self.installed {
            return page(header(
                MARK,
                t!("setup-opens-now"),
                t!("setup-window-closes"),
                cx,
            ));
        }
        let title = match self.there {
            Some(_) => t!("setup-updating"),
            None => t!("setup-installing"),
        };
        let doing = match self.closing {
            true => t!("setup-closing"),
            false => t!("setup-copying"),
        };
        let percent = (self.copied * 100.) as u32;
        let cancel = self.cancellable().then(|| {
            edge_button("setup-cancel", t!("common-cancel"), cx)
                .disabled(self.cancelling)
                .on_click(cx.listener(|this, _, window, cx| {
                    // Cancel stands where Install stood: a double click must not reach it.
                    if !this.held() {
                        this.cancel(window, cx);
                    }
                }))
        });
        page(header(MARK, title, t!("setup-opens-itself"), cx))
            .child(
                div()
                    .flex()
                    .justify_between()
                    .mb(px(6.))
                    .text_color(brand.detail)
                    .child(doing.clone())
                    .child(
                        div()
                            .text_color(brand.outline_text)
                            .child(t!("setup-percent", percent = percent)),
                    ),
            )
            .child(
                div()
                    .id("setup-progress")
                    .role(Role::ProgressIndicator)
                    .aria_label(doing)
                    .aria_numeric_value(f64::from(percent))
                    .aria_min_numeric_value(0.)
                    .aria_max_numeric_value(100.)
                    .h(BAR)
                    .rounded(BAR / 2.)
                    .bg(brand.dot_off)
                    .child(
                        div()
                            .h(BAR)
                            .w(relative(self.copied))
                            .rounded(BAR / 2.)
                            .bg(brand.coral),
                    ),
            )
            .child(foot().mt(px(12.)).justify_end().children(cancel))
    }
}

impl Pages for Install {
    fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match (&self.page, self.small()) {
            (Page::Where, _) => self.turn(Page::Ask, window, cx),
            (Page::Work, _) => {}
            (_, Some(small)) => {
                let (_, act) = small.on.unwrap_or(small.away);
                self.act(act, window, cx);
            }
            (_, None) => self.start(false, window, cx),
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Where => self.turn(Page::Ask, window, cx),
            Page::Work => self.cancel(window, cx),
            Page::Ask | Page::Trouble(_) => cx.quit(),
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Work || self.installed {
            cx.quit();
        } else if self.cancellable() {
            self.leaving = true;
            self.cancel(window, cx);
        }
    }

    fn closable(&self) -> bool {
        self.page != Page::Work || self.installed || self.cancellable()
    }
}

impl Render for Install {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match self.small() {
            Some(small) => self.small_page(small, cx).into_any_element(),
            None => match self.page {
                Page::Where => self.where_page(cx).into_any_element(),
                Page::Work => self.work_page(cx).into_any_element(),
                _ => self.ask_page(cx).into_any_element(),
            },
        };
        window::frame(self, self.face.clone(), body, cx)
    }
}

/// A large page: the header, then the empty middle, then what is added.
fn page(header: impl IntoElement) -> gpui::Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .child(header)
        .child(window::gap())
}

/// The lower row of a page.
fn foot() -> gpui::Div {
    div().flex().flex_none().items_center().gap(GAP)
}

/// A chosen folder gets `\<name>` at its end, unless it has that name or is an empty folder.
fn program_folder(chosen: PathBuf, name: &Path) -> PathBuf {
    let named = chosen.file_name().is_some_and(|own| {
        own.to_string_lossy()
            .eq_ignore_ascii_case(&name.to_string_lossy())
    });
    // Never a drive as a whole, even an empty one.
    let empty = chosen.parent().is_some()
        && std::fs::read_dir(&chosen).is_ok_and(|mut all| all.next().is_none());
    match named || empty {
        true => chosen,
        false => chosen.join(name),
    }
}

/// The folder for one user as the window says it: the proposed one without the profile.
fn said(folder: &Path, usual: &Path) -> SharedString {
    let text = folder.to_string_lossy();
    match text.find(r"\AppData\") {
        Some(at) if folder == usual => text[at + 1..].to_owned().into(),
        _ => text.into_owned().into(),
    }
}

/// A folder under Program Files without its drive.
fn short(folder: &Path) -> SharedString {
    let text = folder.to_string_lossy();
    match text.find(r":\Program Files") {
        Some(at) => text[at + 2..].to_owned().into(),
        None => text.into_owned().into(),
    }
}

/// The drive letter a folder is on.
fn drive(folder: &Path) -> Option<char> {
    let Some(Component::Prefix(prefix)) = folder.components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => Some(char::from(letter)),
        _ => None,
    }
}

/// Whether a folder is on a share, by its name or by a drive letter that stands for one.
fn on_network(folder: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = folder.components().next() else {
        return false;
    };
    match prefix.kind() {
        Prefix::UNC(..) | Prefix::VerbatimUNC(..) => true,
        _ => drive(folder).is_some_and(remote_drive),
    }
}

#[cfg(windows)]
fn remote_drive(letter: char) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    const REMOTE: u32 = 4;
    let root = [letter as u16, u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: a text that ends in 0 and outlives the call.
    unsafe { GetDriveTypeW(root.as_ptr()) == REMOTE }
}

#[cfg(not(windows))]
fn remote_drive(_: char) -> bool {
    false
}

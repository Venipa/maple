//! The window that takes Maple off the PC.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use gpui::prelude::*;
use gpui::{Application, Context, Entity, FocusHandle, SharedString, Task, Window, div, px, size};
use i18n::t;
use ui::{ActiveTheme as _, Brand, Scrollbar, Scroller, Spinner};

use super::window::{
    self, GAP, HELD, MARK_SMALL, Pages, REMOVING, SMALL, WIDTH, edge_button, header, main_button,
};
use super::{Removal, RemovalHooks, Trouble};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Page {
    Ask,
    Work,
    Trouble(Trouble),
}

struct Remove {
    may_delete: bool,
    delete: bool,
    /// Maple runs: the page says that it closes.
    open: bool,
    hooks: Arc<dyn RemovalHooks>,
    page: Page,
    /// When the first page came back by itself, with something new to read.
    turned: Option<Instant>,
    /// Set once Maple is off, for the exit code.
    removed: Arc<AtomicBool>,
    work: Option<Task<()>>,
    focus: FocusHandle,
    face: SharedString,
    words: Entity<Scrollbar>,
}

/// Shows the window that removes until it is done or closed. The exit code: `done` after the
/// removal, else `not_allowed`, with Maple still there. `app` carries Maple's asset source.
pub fn remove(app: Application, removal: Removal, done: i32, not_allowed: i32) -> i32 {
    let removed = Arc::new(AtomicBool::new(false));
    let out = removed.clone();
    window::run(
        app,
        size(px(WIDTH), px(REMOVING)),
        None,
        move |window, cx| Remove::new(removal, out, window, cx),
        || {},
    );
    match removed.load(Ordering::SeqCst) {
        true => done,
        false => not_allowed,
    }
}

impl Remove {
    fn new(
        removal: Removal,
        removed: Arc<AtomicBool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            may_delete: removal.may_delete,
            delete: false,
            open: removal.open,
            hooks: removal.hooks,
            page: Page::Ask,
            turned: None,
            removed,
            work: None,
            focus,
            face: window::face(cx),
            words: cx.new(|_| Scrollbar::inset()),
        }
    }

    fn turn(&mut self, page: Page, window: &mut Window, cx: &mut Context<Self>) {
        self.page = page;
        window.resize(match self.page {
            Page::Ask | Page::Work => size(px(WIDTH), px(REMOVING)),
            Page::Trouble(_) => SMALL,
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn start(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == Page::Work || self.turned.is_some_and(|at| at.elapsed() < HELD) {
            return;
        }
        // It closes only a Maple that the page has spoken of.
        let (hooks, close) = (self.hooks.clone(), self.open);
        let delete = self.may_delete && self.delete;
        self.work = Some(window::off_thread(
            move |tell| {
                let result = catch_unwind(AssertUnwindSafe(|| hooks.remove(delete, close)))
                    .unwrap_or_else(|_| Err(Trouble::Failed(t!("unsetup-stopped").into())));
                tell(result);
            },
            Self::hear,
            window,
            cx,
        ));
        self.turn(Page::Work, window, cx);
    }

    fn hear(&mut self, result: Result<(), Trouble>, window: &mut Window, cx: &mut Context<Self>) {
        let open = matches!(result, Err(Trouble::Open { others: false }));
        let said = std::mem::replace(&mut self.open, open);
        match result {
            Ok(()) => {
                self.removed.store(true, Ordering::SeqCst);
                cx.quit();
            }
            Err(Trouble::NotAllowed) => self.turn(Page::Ask, window, cx),
            // Opened after the page was there: first the page says so.
            Err(_) if open && !said => {
                self.turned = Some(Instant::now());
                self.turn(Page::Ask, window, cx);
            }
            Err(why) => {
                // Only files stayed behind: Maple itself is off.
                if matches!(why, Trouble::Left(_)) {
                    self.removed.store(true, Ordering::SeqCst);
                }
                self.turn(Page::Trouble(why), window, cx);
            }
        }
    }

    fn trouble_page(&self, why: &Trouble, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, line): (SharedString, SharedString) = match why {
            Trouble::Left(what) => (t!("unsetup-done-title"), what.clone().into()),
            Trouble::Open { others } => (
                t!("setup-open-title"),
                match others {
                    true => t!("setup-others"),
                    false => t!("unsetup-still-open"),
                },
            ),
            Trouble::Failed(what) | Trouble::OtherWay(what) => {
                (t!("unsetup-failed-title"), what.clone().into())
            }
            _ => (t!("unsetup-failed-title"), t!("unsetup-failed")),
        };
        let close = edge_button("setup-away", t!("setup-close"), cx)
            .on_click(cx.listener(|_, _, _, cx| cx.quit()));
        // Once it is off there is nothing to try again.
        let again = (!matches!(why, Trouble::Left(_))).then(|| {
            main_button(
                "setup-on",
                t!("setup-try-again"),
                cx.listener(|this, _, window, cx| this.start(window, cx)),
                cx,
            )
        });
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(GAP)
            .child(
                div().flex_1().min_h_0().flex().flex_col().child(
                    Scroller::new("setup-words", &self.words)
                        .child(header(MARK_SMALL, title, line, cx)),
                ),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(GAP)
                    .child(close)
                    .children(again),
            )
    }

    fn ask_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let brand = Brand::of(cx.theme());
        let working = self.page == Page::Work;
        let title = match working {
            true => t!("unsetup-removing"),
            false => t!("unsetup-title"),
        };
        let line = match self.open {
            true => t!("unsetup-detail-open"),
            false => t!("unsetup-detail"),
        };
        let delete = self.delete;
        let what = match self.may_delete {
            // In a row of its own, so the box is as wide as its words and not as the window.
            true => div()
                .flex()
                .child(
                    window::check("setup-delete", delete, t!("unsetup-delete"), cx)
                        .disabled(working)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.delete = !delete;
                            cx.notify();
                        })),
                )
                .into_any_element(),
            false => div()
                .text_color(brand.detail)
                .child(t!("unsetup-keeps"))
                .into_any_element(),
        };
        let foot = div()
            .flex()
            .justify_end()
            .items_center()
            .gap(GAP)
            .mt(px(14.));
        let foot = match working {
            true => foot
                .h(cx.theme().metrics.control)
                .child(Spinner::new("setup-removing").text_color(brand.title)),
            false => foot
                .child(
                    edge_button("setup-away", t!("common-cancel"), cx)
                        .on_click(cx.listener(|_, _, _, cx| cx.quit())),
                )
                .child(main_button(
                    "setup-remove",
                    t!("unsetup-remove"),
                    cx.listener(|this, _, window, cx| this.start(window, cx)),
                    cx,
                )),
        };
        div()
            .flex_1()
            .flex()
            .flex_col()
            .child(header(MARK_SMALL, title, line, cx))
            .child(window::gap())
            .child(what)
            .child(foot)
    }
}

impl Pages for Remove {
    fn focus(&self) -> &FocusHandle {
        &self.focus
    }

    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Trouble(Trouble::Left(_)) => cx.quit(),
            _ => self.start(window, cx),
        }
    }

    fn escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(window, cx);
    }

    /// Not while files go.
    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Work {
            cx.quit();
        }
    }

    fn closable(&self) -> bool {
        self.page != Page::Work
    }
}

impl Render for Remove {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = match &self.page {
            Page::Trouble(why) => self.trouble_page(why, cx).into_any_element(),
            Page::Ask | Page::Work => self.ask_page(cx).into_any_element(),
        };
        window::frame(self, self.face.clone(), body, cx)
    }
}

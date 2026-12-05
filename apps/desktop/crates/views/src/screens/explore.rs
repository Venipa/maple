use std::rc::Rc;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Entity, FontWeight, Pixels, Render, ScrollHandle, SharedString, Window,
    div,
};
use i18n::t;
use music::{GenreItem, GenreSection};
use state::{Explore, Genres, Playback};
use ui::{ActiveTheme as _, Mode, Scrollbar, Scroller, Text, vacant};

use crate::chrome::Chrome;
use crate::shared::cells;
use crate::shared::shelves::Shelves;
use crate::shared::trouble;

const STEADY: Pixels = gpui::px(0.5);

/// The Explore page: the provider's new releases and charts as shelves, then the moods and
/// genres to browse. Everything on it is public, so a guest sees it too.
pub(crate) struct ExploreView {
    explore: Entity<Explore>,
    genres: Entity<Genres>,
    shelves: Entity<Shelves>,
    scrollbar: Entity<Scrollbar>,
    /// The shelves of both entities as one list, rebuilt when either changes.
    sections: Rc<Vec<GenreSection>>,
    width: Pixels,
}

impl ExploreView {
    pub(crate) fn new(
        explore: Entity<Explore>,
        genres: Entity<Genres>,
        playback: Entity<Playback>,
        cx: &mut Context<Self>,
    ) -> Self {
        let id = cx.entity_id();
        let shelves = cx.new(|_| Shelves::new("explore-shelf", id, playback.clone()));

        cx.observe(&explore, |this, _, cx| this.gather(cx)).detach();
        cx.observe(&genres, |this, _, cx| this.gather(cx)).detach();
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        cx.observe(&shelves, |_, _, cx| cx.notify()).detach();
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();

        Self {
            explore,
            genres,
            shelves,
            scrollbar: cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(id)),
            sections: Rc::new(Vec::new()),
            width: Pixels::ZERO,
        }
    }

    /// Asks for what the page shows. Both entities fetch once and keep it.
    pub(crate) fn load(&self, cx: &mut Context<Self>) {
        self.explore.update(cx, |explore, cx| explore.load(cx));
        self.genres.update(cx, |genres, cx| genres.load(cx));
    }

    /// Fetches the shelves again, past what is held.
    pub(crate) fn refresh(&self, cx: &mut Context<Self>) {
        self.explore.update(cx, |explore, cx| explore.reload(cx));
    }

    /// Whether the page is still waiting for its first shelves.
    pub(crate) fn is_loading(&self, cx: &gpui::App) -> bool {
        self.explore.read(cx).is_loading() || self.genres.read(cx).is_loading()
    }

    fn gather(&mut self, cx: &mut Context<Self>) {
        let mut sections = self.explore.read(cx).sections().as_ref().clone();
        let genres = self.genres.read(cx).genres();
        if !genres.is_empty() {
            sections.push(GenreSection {
                title: i18n::lookup("explore-genres", None).to_string(),
                items: genres.iter().cloned().map(GenreItem::Genre).collect(),
            });
        }
        self.sections = Rc::new(sections);
        self.shelves.update(cx, |shelves, _| shelves.reset());
        cx.notify();
    }

    /// The page a load that failed shows instead of its shelves, with a button that tries again.
    fn failure(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let explore = self.explore.read(cx);
        if !explore.sections().is_empty() {
            return None;
        }
        let reason = match trouble::unreachable("explore", cx) {
            true => None,
            false => Some(explore.error()?.to_owned()),
        };
        let again = self.explore.clone();

        Some(
            trouble::lost(
                "explore-lost",
                t!("trouble-not-loaded"),
                reason.as_deref(),
                move |_, _, cx| again.update(cx, |explore, cx| explore.reload(cx)),
                cx,
            )
            .size_full()
            .into_any_element(),
        )
    }
}

impl Render for ExploreView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(failure) = self.failure(cx) {
            return div()
                .id("explore-failure")
                .role(Role::Alert)
                .flex()
                .flex_col()
                .size_full()
                .child(failure)
                .into_any_element();
        }

        let theme = *cx.theme();
        let pad = theme.metrics.inset;
        let room = cells::content_width(window, pad * 2., cx);
        if (room - self.width).abs() >= STEADY {
            self.width = room;
        }

        let loading = self.is_loading(cx);
        let sections = self.sections.clone();
        let empty = !loading && sections.is_empty();
        let width = self.width;
        let shelves = self
            .shelves
            .update(cx, |shelves, cx| match loading && sections.is_empty() {
                true => shelves.pending(width, cx),
                false => vec![shelves.render(sections, Mode::Grid, width, window, cx)],
            });
        let title = t!("nav-explore");

        div()
            .flex()
            .flex_col()
            .size_full()
            .child(
                Scroller::new("explore", &self.scrollbar)
                    .hold()
                    .bottom_inset(Chrome::bottom(cx))
                    .py(pad)
                    .px(pad + Chrome::margin(window, cx))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_8()
                            .child(heading_of(title, &theme))
                            .when(empty, |this| {
                                let label = t!("explore-empty");
                                this.child(
                                    div()
                                        .id("explore-empty")
                                        .role(Role::Status)
                                        .aria_label(label.clone())
                                        .child(vacant(label, cx)),
                                )
                            })
                            .children(shelves),
                    ),
            )
            .into_any_element()
    }
}

/// The page's title, as the genre page sets its own.
fn heading_of(title: SharedString, theme: &ui::Theme) -> impl IntoElement {
    div()
        .id("explore-title")
        .role(Role::Heading)
        .aria_level(1)
        .aria_label(title.clone())
        .text_size(theme.text(Text::Display))
        .font_weight(FontWeight::BOLD)
        .child(title)
}

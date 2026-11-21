use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{Context, Entity, Pixels, Render, ScrollHandle, Window, div};
use i18n::t;
use state::{Io, Maple, Playback, Related};
use ui::{ActiveTheme as _, Mode, Scrollbar, Scroller, vacant};

use crate::shared::shelves::Shelves;
use crate::shared::trouble;

const STEADY: Pixels = gpui::px(0.5);

/// The expanded player's Related tab: the playing track's related shelves, drawn with the
/// shelves the Explore page uses. Its first render starts `Related` following the track.
pub(crate) struct RelatedPane {
    related: Entity<Related>,
    shelves: Entity<Shelves>,
    scrollbar: Entity<Scrollbar>,
    width: Pixels,
}

impl RelatedPane {
    pub(crate) fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        let session = Maple::global(cx).session.clone();
        let io = Io::global(cx);
        let related = cx.new(|cx| Related::new(session, playback.clone(), io, cx));
        let id = cx.entity_id();
        let shelves = cx.new(|_| Shelves::new("related-shelf", id, playback));
        cx.observe(&related, |this, _, cx| {
            this.shelves.update(cx, |shelves, _| shelves.reset());
            cx.notify();
        })
        .detach();
        cx.observe(&shelves, |_, _, cx| cx.notify()).detach();

        Self {
            related,
            shelves,
            scrollbar: cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(id)),
            width: Pixels::ZERO,
        }
    }
}

impl Render for RelatedPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.related.update(cx, |related, cx| related.load(cx));
        let related = self.related.read(cx);
        let sections = related.sections();
        let loading = related.is_loading();
        let error = related.error().map(str::to_owned);

        if sections.is_empty() && !loading {
            let again = self.related.clone();
            let label = t!("player-related-empty");
            return match error {
                Some(reason) => trouble::lost(
                    "player-related-lost",
                    t!("trouble-not-loaded"),
                    Some(&reason),
                    move |_, _, cx| again.update(cx, |related, cx| related.reload(cx)),
                    cx,
                )
                .size_full()
                .into_any_element(),
                None => vacant(label.clone(), cx)
                    .id("player-related-empty")
                    .role(Role::Label)
                    .aria_value(label)
                    .size_full()
                    .into_any_element(),
            };
        }

        let pad = cx.theme().metrics.inset;
        // The pane's width is only known once it has been laid out.
        let room = self.scrollbar.read(cx).scroll().bounds().size.width - pad * 2.;
        if room <= Pixels::ZERO {
            window.request_animation_frame();
        } else if (room - self.width).abs() >= STEADY {
            self.width = room;
        }
        let width = self.width;
        let shelves = self
            .shelves
            .update(cx, |shelves, cx| match sections.is_empty() {
                true => shelves.pending(width, cx),
                false => vec![shelves.render(sections, Mode::Grid, width, window, cx)],
            });

        div()
            .size_full()
            .child(
                Scroller::new("player-related", &self.scrollbar)
                    .hold()
                    .px(pad)
                    .child(div().flex().flex_col().gap_8().children(shelves)),
            )
            .into_any_element()
    }
}

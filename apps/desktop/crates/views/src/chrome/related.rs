use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{Context, Entity, Pixels, Render, ScrollHandle, Window, div};
use i18n::t;
use music::{GenreItem, GenreSection};
use state::{Io, Maple, Playback, Related};
use std::rc::Rc;
use ui::{Mode, Scrollbar, Scroller, vacant};

use crate::shared::shelves::Shelves;
use crate::shared::trouble;

/// The expanded player's Related tab: the playing track's related shelves, drawn with the
/// shelves the Explore page uses. Its first render starts `Related` following the track.
pub(crate) struct RelatedPane {
    related: Entity<Related>,
    shelves: Entity<Shelves>,
    scrollbar: Entity<Scrollbar>,
}

impl RelatedPane {
    pub(crate) fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        let session = Maple::global(cx).session.clone();
        let io = Io::global(cx);
        let related = cx.new(|cx| Related::new(session, playback.clone(), io, cx));
        let id = cx.entity_id();
        let shelves = cx.new(|_| Shelves::new("related-shelf", id, playback).compact());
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

        // Songs stack as rows like Up next's; the other shelves are small rails below them.
        let songs = sections
            .iter()
            .position(|section| !section.items.is_empty() && section.items.iter().all(is_track));
        let rest: Rc<Vec<GenreSection>> = Rc::new(
            sections
                .iter()
                .enumerate()
                .filter(|(place, _)| Some(*place) != songs)
                .map(|(_, section)| section.clone())
                .collect(),
        );
        let shelves = self.shelves.update(cx, |shelves, cx| {
            let mut drawn = Vec::new();
            match sections.is_empty() {
                true => drawn.extend(shelves.pending(Pixels::ZERO, cx)),
                false => {
                    drawn.extend(songs.map(|place| shelves.songs(place, &sections[place], cx)));
                    if !rest.is_empty() {
                        drawn.push(shelves.render(rest, Mode::Grid, Pixels::ZERO, window, cx));
                    }
                }
            }
            drawn
        });

        div()
            .size_full()
            .child(
                Scroller::new("player-related", &self.scrollbar)
                    .hold()
                    .px_2()
                    .child(div().flex().flex_col().gap_8().children(shelves)),
            )
            .into_any_element()
    }
}

/// Whether a shelf item is a song.
fn is_track(item: &GenreItem) -> bool {
    matches!(item, GenreItem::Track(_))
}

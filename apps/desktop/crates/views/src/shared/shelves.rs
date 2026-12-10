use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Axis, Context, Div, ElementId, Entity, EntityId, Pixels, Point, ScrollEvent,
    ScrollHandle, SharedString, Stateful, WeakEntity, Window, div, point, px,
};
use std::rc::Rc;

use i18n::t;
use music::{GenreItem, GenreSection, Track};
use state::Playback;
use ui::{
    ActiveTheme as _, Button, Card, Deck, Glide, Hold, Mode, Skeleton, Text, heading, snapped,
};

use crate::shared::album_grid::CARD_MIN;
use crate::shared::cards;

const PLATE: Pixels = px(260.);
const LANES: usize = 5;
const ROWS: usize = 3;
const STEADY: Pixels = px(0.5);
const PENDING: usize = 3;
pub(crate) const RAIL_GAP: Pixels = px(16.);
const STACK_GAP: Pixels = px(32.);
const LANE_GAP: Pixels = px(8.);
const HEADING_GAP: Pixels = px(12.);
const LEADING: f32 = 1.4;
const HEADING: Pixels = px(140.);
/// The card width of a compact shelf and how many of them it counts as fitting across.
const COMPACT_TILE: Pixels = px(132.);
const COMPACT_COLUMNS: usize = 3;

pub(crate) struct Shelves {
    id: &'static str,
    host: EntityId,
    playback: Entity<Playback>,
    rails: Vec<(ScrollHandle, Glide)>,
    compact: bool,
}

impl Shelves {
    pub(crate) fn new(id: &'static str, host: EntityId, playback: Entity<Playback>) -> Self {
        Self {
            id,
            host,
            playback,
            rails: Vec::new(),
            compact: false,
        }
    }

    /// Draws small cards of a fixed width in place of the page's wide ones, so the shelves fit
    /// a narrow column without measuring it.
    pub(crate) fn compact(mut self) -> Self {
        self.compact = true;
        self
    }

    /// The card width and the number of cards that fit across a shelf `width` wide.
    fn tile(&self, width: Pixels) -> (Pixels, usize) {
        match self.compact {
            true => (COMPACT_TILE, COMPACT_COLUMNS),
            false => rail_tiles(width),
        }
    }

    /// How far an arrow pages: whole columns, or the viewport for the compact shelf.
    fn step(&self, width: Pixels) -> Option<Pixels> {
        match self.compact {
            true => None,
            false => {
                let (tile, columns) = self.tile(width);
                Some(page(tile, columns))
            }
        }
    }

    /// A section as a list of full-width rows under its heading, for songs that read better
    /// stacked than sideways. Rows sit at the column's own padding, not the page inset.
    pub(crate) fn songs(&self, place: usize, section: &GenreSection, cx: &App) -> AnyElement {
        let total = section.items.len();

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(shelf_heading(
                self.tag("heading", place),
                i18n::translate(&section.title),
                cx,
            ))
            .child(
                div()
                    .id(self.tag("songs", place))
                    .role(Role::List)
                    .aria_label(i18n::translate(&section.title))
                    .flex()
                    .flex_col()
                    .children(section.items.iter().enumerate().map(|(index, item)| {
                        cards::item_card(
                            slot("song", place * 1000 + index),
                            item,
                            &self.playback,
                            cx,
                        )
                        .aria_position_in_set(index + 1)
                        .aria_size_of_set(total)
                        .into_any_element()
                    })),
            )
            .into_any_element()
    }

    fn tag(&self, kind: &str, place: usize) -> SharedString {
        SharedString::from(format!("{}-{kind}-{place}", self.id))
    }

    /// Draws loading rows through the page edges, with their headings inside the content inset.
    pub(crate) fn pending(&self, width: Pixels, cx: &App) -> Vec<AnyElement> {
        let theme = *cx.theme();
        let (tile, columns) = self.tile(width);

        (0..PENDING)
            .map(|shelf| {
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        Skeleton::new()
                            .w(HEADING)
                            .h(theme.text(Text::Large))
                            .rounded(theme.radius),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(RAIL_GAP)
                            .overflow_hidden()
                            .children((0..columns).map(|place| {
                                Card::skeleton(self.tag("pending", shelf * 100 + place)).tile(tile)
                            })),
                    )
                    .into_any_element()
            })
            .collect()
    }

    pub(crate) fn reset(&mut self) {
        self.rails.clear();
    }

    /// Virtualizes full-width sections while keeping headings and lists inside the content inset.
    pub(crate) fn render(
        &mut self,
        sections: Rc<Vec<GenreSection>>,
        mode: Mode,
        width: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        while self.rails.len() < sections.len() {
            let mut glide = Glide::default();
            glide.watch(self.host);
            self.rails.push((ScrollHandle::new(), glide));
        }
        for (scroll, glide) in &self.rails {
            glide.sync(scroll);
        }

        let heights: Vec<Pixels> = sections
            .iter()
            .map(|section| self.height(section, mode, width, window, cx))
            .collect();
        let me = cx.entity().downgrade();

        let stack = Deck::new(self.tag("stack", 0))
            .hold()
            .rows(heights)
            .gap(STACK_GAP)
            .draw(move |place, window, cx| {
                let Some(view) = me.upgrade() else {
                    return div().into_any_element();
                };
                let Some(section) = sections.get(place) else {
                    return div().into_any_element();
                };
                let holder = view.downgrade();
                let shelves = view.read(cx);

                match mode {
                    Mode::Grid => shelves.rail(place, &sections, width, &holder, window, cx),
                    Mode::List => shelves.lane(place, section, width, window, cx),
                }
            });

        // Sections span the page so the deck's row clips do not cut off sideways cards.
        div()
            .relative()
            .mx(-cx.theme().metrics.inset)
            .child(stack)
            .into_any_element()
    }

    fn height(
        &self,
        section: &GenreSection,
        mode: Mode,
        width: Pixels,
        window: &Window,
        cx: &App,
    ) -> Pixels {
        let theme = *cx.theme();
        let head = head(window, cx) + HEADING_GAP;
        let body = match mode {
            Mode::Grid => Card::tile_height(self.tile(width).0, window, cx),
            Mode::List => {
                let lanes = lanes(width);
                let rows = section.items.len().min(lanes * ROWS).div_ceil(lanes);
                let row = snapped(theme.metrics.list_row, window);
                row * rows as f32 + LANE_GAP * rows.saturating_sub(1) as f32
            }
        };

        head + body
    }

    /// Lays out a section as inset columns without horizontal scrolling.
    fn lane(
        &self,
        place: usize,
        section: &GenreSection,
        width: Pixels,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let lanes = lanes(width);
        let total = section.items.len().min(lanes * ROWS);
        let cards = section
            .items
            .iter()
            .take(total)
            .enumerate()
            .map(|(index, item)| {
                self.card(place * 100 + index, item, None, cx)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(total)
                    .into_any_element()
            })
            .collect();

        div()
            .flex()
            .flex_col()
            .px(cx.theme().metrics.inset)
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_end()
                    .h(head(window, cx))
                    .child(shelf_heading(
                        self.tag("heading", place),
                        i18n::translate(&section.title),
                        cx,
                    )),
            )
            .child(spread(cards, lanes))
            .into_any_element()
    }

    /// A section's heading over its cards in a sideways scroller. The scroller reaches past the
    /// content by the page inset on either side and fades its cards out across that inset, so
    /// at rest the fades lie over empty room.
    fn rail(
        &self,
        place: usize,
        sections: &Rc<Vec<GenreSection>>,
        width: Pixels,
        me: &WeakEntity<Self>,
        window: &Window,
        cx: &App,
    ) -> AnyElement {
        let Some(section) = sections.get(place) else {
            return div().into_any_element();
        };
        let (card, columns) = self.tile(width);
        let (handle, glide) = self.rails[place].clone();
        let crowded = section.items.len() > columns;
        let feed = sections.clone();
        let drawn = me.clone();
        let tall = Card::tile_height(card, window, cx);
        let inset = cx.theme().metrics.inset;

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .px(cx.theme().metrics.inset)
                    .items_end()
                    .justify_between()
                    .gap_4()
                    .h(head(window, cx))
                    .child(shelf_heading(
                        self.tag("heading", place),
                        i18n::translate(&section.title),
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_2()
                            .children(play_all(
                                self.tag("play-all", place),
                                &section.items,
                                &self.playback,
                            ))
                            .when(crowded, |this| {
                                this.child(self.arrows(
                                    place,
                                    &handle,
                                    &glide,
                                    self.step(width),
                                    me,
                                ))
                            }),
                    ),
            )
            .child(
                div().px(inset).child(Hold::new(
                    (self.id, place),
                    Axis::Horizontal,
                    &handle,
                    div()
                        .id((self.id, place))
                        .w_full()
                        .h(tall)
                        .overflow_x_scroll()
                        .restrict_scroll_to_axis()
                        .track_scroll(&handle)
                        .on_scroll({
                            let scroll = handle.clone();
                            move |event: &ScrollEvent, window, cx| {
                                ui::hold_swipe(event, &scroll, cx);
                                if !sideways(event) {
                                    return;
                                }
                                glide.nudge(&scroll, window);
                            }
                        })
                        .child(
                            Deck::new(self.tag("rail", place))
                                .across()
                                .hold()
                                .rows(section.items.iter().map(|_| card))
                                .gap(RAIL_GAP)
                                .draw(move |index, _, cx| {
                                    let Some(view) = drawn.upgrade() else {
                                        return div().into_any_element();
                                    };
                                    let Some(items) = feed.get(place).map(|section| &section.items)
                                    else {
                                        return div().into_any_element();
                                    };
                                    let Some(item) = items.get(index) else {
                                        return div().into_any_element();
                                    };

                                    view.read(cx)
                                        .card(place * 100 + index, item, Some(card), cx)
                                        .aria_position_in_set(index + 1)
                                        .aria_size_of_set(items.len())
                                        .into_any_element()
                                }),
                        ),
                )),
            )
            .into_any_element()
    }

    fn arrows(
        &self,
        place: usize,
        handle: &ScrollHandle,
        glide: &Glide,
        step: Option<Pixels>,
        me: &WeakEntity<Self>,
    ) -> AnyElement {
        let at = glide.goal(handle).x;
        let reach = handle.max_offset().x;

        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                self.arrow(self.tag("previous", place), false, handle, glide, step, me)
                    .disabled(at >= -STEADY),
            )
            .child(
                self.arrow(self.tag("next", place), true, handle, glide, step, me)
                    .disabled(reach > Pixels::ZERO && at <= STEADY - reach),
            )
            .into_any_element()
    }

    fn arrow(
        &self,
        id: impl Into<ElementId>,
        forward: bool,
        handle: &ScrollHandle,
        glide: &Glide,
        step: Option<Pixels>,
        me: &WeakEntity<Self>,
    ) -> Button {
        let handle = handle.clone();
        let glide = glide.clone();
        let me = me.clone();

        Button::new(id)
            .small()
            .outline()
            .icon(match forward {
                true => "icons/chevron-right.svg",
                false => "icons/chevron-left.svg",
            })
            .tooltip(match forward {
                true => "common-next",
                false => "common-previous",
            })
            .on_click(move |_, window, cx| {
                slide(&handle, &glide, forward, step, window);
                me.update(cx, |_, cx| cx.notify()).ok();
            })
    }

    fn card(&self, id: usize, item: &GenreItem, tile: Option<Pixels>, cx: &App) -> Card {
        cards::item_card(slot("item", id), item, &self.playback, cx)
            .map(|card| dressed(card, tile, cx))
    }
}

pub(crate) fn plate(
    id: impl Into<ElementId>,
    genre: &music::Genre,
    tile: Option<Pixels>,
    cx: &App,
) -> Card {
    cards::genre_card(id, genre).map(|card| dressed(card, tile, cx))
}

pub(crate) fn grid(
    id: &'static str,
    genres: Rc<Vec<music::Genre>>,
    width: Pixels,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let lanes = lanes(width);
    let row = snapped(cx.theme().metrics.list_row, window);
    let rows = genres.len().div_ceil(lanes);

    Deck::new(id)
        .hold_items((0..rows).map(|row| row * lanes))
        .rows((0..rows).map(|_| row))
        .gap(LANE_GAP)
        .draw(move |place, _, cx| {
            let first = place * lanes;
            let cells = (first..(first + lanes).min(genres.len())).map(|index| {
                plate((id, index), &genres[index], None, cx)
                    .aria_position_in_set(index + 1)
                    .aria_size_of_set(genres.len())
            });

            div()
                .flex()
                .w_full()
                .gap_2()
                .children(cells.map(|cell| div().flex().flex_col().flex_1().min_w_0().child(cell)))
                .into_any_element()
        })
        .into_any_element()
}

/// A "Play all" button for a shelf made only of songs, which queues them in order through
/// `Playback`. A shelf with anything else in it, or nothing, gets none.
pub(crate) fn play_all(
    id: impl Into<ElementId>,
    items: &[GenreItem],
    playback: &Entity<Playback>,
) -> Option<Button> {
    let tracks: Vec<Track> = items
        .iter()
        .map_while(|item| match item {
            GenreItem::Track(track) => Some(track.clone()),
            _ => None,
        })
        .collect();
    if tracks.is_empty() || tracks.len() != items.len() {
        return None;
    }
    let playback = playback.clone();

    Some(
        Button::new(id)
            .small()
            .outline()
            .icon("icons/play.svg")
            .label(t!("common-play-all"))
            .on_click(move |_, _, cx| {
                let tracks = tracks.clone();
                playback.update(cx, |playback, cx| playback.start_any(tracks, None, cx));
            }),
    )
}

/// The card width and column count of a rail `width` wide, so the cards and their gaps fill
/// the row exactly and nothing is cut at the edge.
pub(crate) fn rail_tiles(width: Pixels) -> (Pixels, usize) {
    let columns = (((width + RAIL_GAP) / (CARD_MIN + RAIL_GAP)).floor().max(1.)) as usize;
    let tile = ((width - RAIL_GAP * (columns - 1) as f32) / columns as f32).floor();

    (tile.max(CARD_MIN.min(width)), columns)
}

/// How far a rail moves to turn one page: `columns` cards and the gaps after them.
pub(crate) fn page(tile: Pixels, columns: usize) -> Pixels {
    (tile + RAIL_GAP) * columns as f32
}

/// How many columns a grid of genre plates `width` wide lays out.
pub(crate) fn lanes(width: Pixels) -> usize {
    ((width / PLATE).floor().max(1.) as usize).min(LANES)
}

fn spread(cards: Vec<AnyElement>, lanes: usize) -> Div {
    let mut columns: Vec<Vec<AnyElement>> = (0..lanes).map(|_| Vec::new()).collect();
    for (place, card) in cards.into_iter().enumerate() {
        columns[place % lanes].push(card);
    }

    div()
        .flex()
        .w_full()
        .gap_2()
        .children(columns.into_iter().map(|column| {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .flex_col()
                .gap_2()
                .children(column)
        }))
}

fn head(window: &Window, cx: &App) -> Pixels {
    let theme = *cx.theme();

    snapped(theme.text(Text::Title) * LEADING, window).max(theme.metrics.control_small)
}

fn dressed(card: Card, tile: Option<Pixels>, cx: &App) -> Card {
    match tile {
        Some(width) => card.tile(width).flat(),
        None => card.bg(cx.theme().secondary),
    }
}

/// Pages a rail by `step`, whole columns, or by its viewport when no column width is known.
fn slide(
    handle: &ScrollHandle,
    glide: &Glide,
    forward: bool,
    step: Option<Pixels>,
    window: &mut Window,
) {
    let page = step.unwrap_or_else(|| handle.bounds().size.width);
    let at = glide.goal(handle);
    let next = match forward {
        true => at.x - page,
        false => at.x + page,
    };

    glide.aim(handle, point(next, at.y), window);
}

/// One horizontal card rail outside a shelf page: a heading with paging arrows over a
/// sideways scroller. Artist and album pages draw their recommendations with these, so
/// neither rebuilds the scroll plumbing a shelf keeps for its sections.
pub(crate) struct Rail {
    scroll: ScrollHandle,
    glide: Glide,
}

impl Rail {
    /// A rail that reports its scrolls to `host`, the page holding it.
    pub(crate) fn new(host: EntityId) -> Self {
        let mut glide = Glide::default();
        glide.watch(host);
        Self {
            scroll: ScrollHandle::new(),
            glide,
        }
    }

    /// Catches the glide up with its scroller before the frame draws it.
    pub(crate) fn sync(&self) {
        self.glide.sync(&self.scroll);
    }

    /// Puts the rail back at its first card at once, for when it starts showing other cards.
    pub(crate) fn rewind(&self) {
        self.glide.jump(&self.scroll, Point::default());
    }

    /// The rail under its heading: the title with paging arrows beside it while the cards
    /// overflow, the kind pills when the rail has kinds to narrow by, and the cards in a
    /// sideways scroller. `notify` repaints the page holding the rail, which the arrows
    /// need to refresh themselves.
    pub(crate) fn render(
        &self,
        spec: RailSpec,
        window: &Window,
        cx: &mut App,
        notify: &Rc<dyn Fn(&mut App)>,
        draw: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> AnyElement {
        let RailSpec {
            tag,
            place,
            title,
            count,
            tile,
            columns,
            tabs,
            tall,
            lead,
        } = spec;
        let tall = tall.unwrap_or_else(|| Card::tile_height(tile, window, cx));
        let scrolled = self.scroll.clone();
        let glided = self.glide.clone();
        let step = page(tile, columns);
        let arrows = match count > columns {
            true => Some(arrows(tag, place, &self.scroll, &self.glide, step, notify)),
            false => None,
        };

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap_4()
                    .h(head(window, cx))
                    .child(shelf_heading(
                        SharedString::from(format!("{tag}-heading-{place}")),
                        title,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_2()
                            .children(lead)
                            .children(arrows),
                    ),
            )
            .children(tabs)
            .child(Hold::new(
                (tag, place),
                Axis::Horizontal,
                &self.scroll,
                div()
                    .id((tag, place))
                    .w_full()
                    .h(tall)
                    .overflow_x_scroll()
                    .restrict_scroll_to_axis()
                    .track_scroll(&self.scroll)
                    .on_scroll(move |event: &ScrollEvent, window, cx| {
                        ui::hold_swipe(event, &scrolled, cx);
                        if !sideways(event) {
                            return;
                        }
                        glided.nudge(&scrolled, window);
                    })
                    .child(
                        Deck::new(SharedString::from(format!("{tag}-rail-{place}")))
                            .across()
                            .hold()
                            .rows(std::iter::repeat_n(tile, count))
                            .gap(RAIL_GAP)
                            .draw(draw),
                    ),
            ))
            .into_any_element()
    }

    /// The rail while its cards are still on their way: the heading over skeleton tiles.
    pub(crate) fn pending(
        title: SharedString,
        tile: Pixels,
        columns: usize,
        window: &Window,
        cx: &mut App,
    ) -> AnyElement {
        let tall = Card::tile_height(tile, window, cx);

        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_end()
                    .h(head(window, cx))
                    .child(shelf_heading(
                        SharedString::from(format!("rail-pending-heading-{title}")),
                        title,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .w_full()
                    .h(tall)
                    .gap(RAIL_GAP)
                    .overflow_hidden()
                    .children((0..columns).map(|place| {
                        Card::skeleton(("rail-pending", place))
                            .tile(tile)
                            .into_any_element()
                    })),
            )
            .into_any_element()
    }
}

/// What a rail draws: its heading and the cards behind it. `tile` is how wide one card
/// stands and `columns` how many fit across, which is what decides whether the paging
/// arrows show. `tabs` is the tab row, drawn between the heading and the cards. `tall` is how
/// high the cards stand when they are not cover tiles, such as columns of rows.
pub(crate) struct RailSpec {
    pub tag: &'static str,
    pub place: usize,
    pub title: SharedString,
    pub count: usize,
    pub tile: Pixels,
    pub columns: usize,
    pub tabs: Option<AnyElement>,
    pub tall: Option<Pixels>,
    /// Buttons drawn before the paging arrows, such as Play all.
    pub lead: Option<AnyElement>,
}

/// The paging arrows of a rail head, which is what tells a crowded rail from a short one.
fn arrows(
    tag: &'static str,
    place: usize,
    scroll: &ScrollHandle,
    glide: &Glide,
    step: Pixels,
    notify: &Rc<dyn Fn(&mut App)>,
) -> AnyElement {
    let at = glide.goal(scroll).x;
    let reach = scroll.max_offset().x;

    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1()
        .child(
            arrow(
                SharedString::from(format!("{tag}-previous-{place}")),
                false,
                scroll,
                glide,
                step,
                notify,
            )
            .disabled(at >= -STEADY),
        )
        .child(
            arrow(
                SharedString::from(format!("{tag}-next-{place}")),
                true,
                scroll,
                glide,
                step,
                notify,
            )
            .disabled(reach > Pixels::ZERO && at <= STEADY - reach),
        )
        .into_any_element()
}

fn arrow(
    id: SharedString,
    forward: bool,
    scroll: &ScrollHandle,
    glide: &Glide,
    step: Pixels,
    notify: &Rc<dyn Fn(&mut App)>,
) -> Button {
    let scroll = scroll.clone();
    let glide = glide.clone();
    let notify = notify.clone();

    Button::new(id)
        .small()
        .outline()
        .icon(match forward {
            true => "icons/chevron-right.svg",
            false => "icons/chevron-left.svg",
        })
        .tooltip(match forward {
            true => "common-next",
            false => "common-previous",
        })
        .on_click(move |_, window, cx| {
            slide(&scroll, &glide, forward, Some(step), window);
            notify(cx);
        })
}

fn slot(kind: &'static str, place: usize) -> ElementId {
    ElementId::NamedInteger(SharedString::new_static(kind), place as u64)
}

/// Whether a wheel event should glide a rail. Only a notched wheel moving sideways does, since a
/// trackpad scrolls the rail itself and a vertical notch belongs to the page.
fn sideways(event: &ScrollEvent) -> bool {
    !event.delta.precise() && event.delta.pixel_delta(px(1.)).x != Pixels::ZERO
}

/// A shelf or rail title as a level two heading, so screen readers can jump from one shelf to
/// the next. `id` has to be unique on the page.
pub(crate) fn shelf_heading(
    id: impl Into<ElementId>,
    title: SharedString,
    cx: &App,
) -> Stateful<Div> {
    heading(title.clone(), cx)
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(title)
}

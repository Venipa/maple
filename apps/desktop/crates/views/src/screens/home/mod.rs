use std::rc::Rc;

use crate::chrome::Chrome;
use crate::shared::menus::{Item, ItemMenu};
use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, MouseDownEvent, Pixels, Point, Render,
    ScrollHandle, SharedString, WeakEntity, Window, div, px,
};
use i18n::t;
use music::GenreItem;
use router::{Destination, LibraryTab, navigate};
use state::{Home, HomeFilter, Maple, Network, Playback, SessionState};
use ui::{
    ActiveTheme as _, Button, Card, Lazy, Mode, PinKind, Popup, Room, Scrollbar, Scroller, TabBar,
    Text, cover_palette, snapped, vacant,
};

use crate::shared::cards;
use crate::shared::cells;
use crate::shared::shelves::{self, RAIL_GAP, Rail, RailSpec, Shelves, shelf_heading};
use crate::shared::tracks::{PlaybackStatus, playback_status};
use crate::shared::trouble;

const STEADY: Pixels = px(0.5);
/// How many quick-entry tiles open the page at most, the liked songs among them.
const TILES: usize = 6;
/// How much of its cover's colour a tile's fill keeps.
const TILE_TINT: f32 = 0.16;
/// How many song rows stand in one Quick picks column.
const PICK_ROWS: usize = 4;
/// The narrowest a Quick picks column gets before one fewer fits across.
const PICK_COLUMN: Pixels = px(280.);

pub(crate) struct HomeView {
    home: Entity<Home>,
    playback: Entity<Playback>,
    playback_status: PlaybackStatus,
    shelves: Entity<Shelves>,
    width: Pixels,
    picks: Rail,
    scrollbar: Entity<Scrollbar>,
    /// The submenu state of a track's context menu.
    menus: ItemMenu,
    context_menu: Option<(Item, Point<Pixels>)>,
}

impl HomeView {
    pub(crate) fn new(
        home: Entity<Home>,
        playback: Entity<Playback>,
        cx: &mut Context<Self>,
    ) -> Self {
        let me = cx.entity_id();
        let playlist_scrollbar = cx.new(|_| Scrollbar::inset().watching(me));
        let menus = ItemMenu::new(playlist_scrollbar, cx);

        cx.observe(&home, |this, _, cx| {
            this.menus.reset(cx);
            this.context_menu = None;
            cx.notify();
        })
        .detach();
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();

        let library = Maple::global(cx).library.clone();
        cx.observe(&library, |_, _, cx| cx.notify()).detach();
        let session = Maple::global(cx).session.clone();
        cx.observe(&session, |_, _, cx| cx.notify()).detach();

        let shelves = cx.new(|_| Shelves::new("home-shelf", me, playback.clone()));
        cx.observe(&shelves, |_, _, cx| cx.notify()).detach();

        let current_playback = playback_status(&playback, cx);
        cx.observe(&playback, |this, playback, cx| {
            let current = playback_status(&playback, cx);
            if this.playback_status != current {
                this.playback_status = current;
                cx.notify();
            }
        })
        .detach();

        Self {
            home,
            playback,
            playback_status: current_playback,
            shelves,
            width: Pixels::ZERO,
            picks: Rail::new(me),
            scrollbar: cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(me)),
            menus,
            context_menu: None,
        }
    }

    /// Tells the feed whether this page is the one on screen, so it lands changes to what is
    /// drawn only while nobody is looking.
    pub(crate) fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.home
            .update(cx, |home, cx| home.set_visible(visible, cx));
    }

    /// Fetches the feed and the library it mixes from again.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        self.home.update(cx, |home, cx| home.refresh(cx));
    }

    /// Whether Quick picks or the shelves are still on their way.
    pub(crate) fn is_loading(&self, cx: &App) -> bool {
        let home = self.home.read(cx);
        home.is_loading(cx) || home.is_feeding()
    }

    /// The chip row at the top of the page, scrolling with it: All, the files on this computer
    /// when there are any, and the provider's moods. A row with nothing to choose between is left
    /// out.
    fn chips(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let theme = *cx.theme();
        let home = self.home.read(cx);
        let filter = home.filter().clone();
        let local = !Maple::global(cx).session.read(cx).local_paths().is_empty();
        let mut choices = vec![(
            SharedString::new_static("home-chip-all"),
            t!("home-filter-all"),
            HomeFilter::All,
        )];
        if local {
            choices.push((
                SharedString::new_static("home-chip-local"),
                t!("home-filter-local"),
                HomeFilter::Local,
            ));
        }
        choices.extend(home.chips().iter().map(|chip| {
            (
                SharedString::from(format!("home-chip-{}", chip.title)),
                SharedString::from(chip.title.clone()),
                HomeFilter::Chip(chip.params.clone()),
            )
        }));
        if choices.len() < 2 {
            return None;
        }
        let chosen = choices.iter().position(|(_, _, choice)| *choice == filter);
        let view = cx.entity().downgrade();

        Some(
            div()
                .flex_none()
                .py(theme.metrics.pad)
                .child(
                    TabBar::new("home-chips")
                        .name(t!("home-filters"))
                        .max_w_full()
                        .reveal(chosen)
                        .items(choices.into_iter().map(|(id, label, choice)| {
                            let view = view.clone();
                            Button::new(id)
                                .label(label)
                                .small()
                                .selected(choice == filter)
                                .on_click(move |_, _, cx| {
                                    let choice = choice.clone();
                                    view.update(cx, |this, cx| {
                                        this.picks.rewind();
                                        this.context_menu = None;
                                        this.home.update(cx, |home, cx| home.select(choice, cx));
                                    })
                                    .ok();
                                })
                        })),
                )
                .into_any_element(),
        )
    }

    /// The time-of-day greeting that opens the page, with the account's first name when one is
    /// signed in.
    fn greeting(&self, cx: &Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let session = Maple::global(cx).session.read(cx);
        let name = match session.state() {
            SessionState::SignedIn(profile) if session.authenticated() => profile
                .display_name
                .split_whitespace()
                .next()
                .map(str::to_owned),
            _ => None,
        };
        let part = match jiff::Zoned::now().hour() {
            5..=11 => "morning",
            12..=17 => "afternoon",
            _ => "evening",
        };
        let greeting = match name {
            Some(name) => t!("home-greeting-named", part = part, name = name.as_str()),
            None => t!("home-greeting", part = part),
        };

        div()
            .id("home-greeting")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(greeting.clone())
            .text_size(theme.text(Text::Display))
            .font_weight(FontWeight::BOLD)
            .child(greeting)
            .into_any_element()
    }

    /// The quick-entry tiles under the greeting: the liked songs while an account is signed in,
    /// then what was played lately, each tinted with its cover's colour. They reflow into fewer
    /// columns as the room narrows.
    fn tiles(&self, window: &Window, cx: &Context<Self>) -> Option<AnyElement> {
        let theme = *cx.theme();
        let home = self.home.read(cx);
        let liked =
            Maple::global(cx).session.read(cx).authenticated() && *home.filter() == HomeFilter::All;
        let recent = home.recent();
        let shown = recent.len().min(TILES - usize::from(liked));
        let total = shown + usize::from(liked);
        if total == 0 {
            return None;
        }
        let columns = match Chrome::room(window, cx) {
            room if room.fits(Room::Wide) => 3,
            room if room.fits(Room::Snug) => 2,
            _ => 1,
        };
        let me = cx.entity().downgrade();

        let mut tiles: Vec<AnyElement> = Vec::with_capacity(total);
        if liked {
            tiles.push(
                Card::new("home-tile-liked", t!("library-liked-songs"))
                    .fallback(PinKind::Liked.icon())
                    .accent()
                    .meta(t!("kind-playlist"))
                    .bg(theme.cover_fill(None).background.opacity(TILE_TINT))
                    .aria_position_in_set(1)
                    .aria_size_of_set(total)
                    .press(|_, _, cx| navigate(Destination::Library(LibraryTab::Songs), cx))
                    .into_any_element(),
            );
        }
        tiles.extend(recent.iter().take(shown).enumerate().map(|(place, item)| {
            let fill = theme.cover_fill(cover(item).and_then(|cover| cover_palette(cover, cx)));
            let me = me.clone();
            let items = recent.clone();
            cards::listed(("home-tile", place), item, &self.playback, cx)
                .bg(fill.background.opacity(TILE_TINT))
                .aria_position_in_set(place + 1 + usize::from(liked))
                .aria_size_of_set(total)
                .menu(move |event, _, cx| open_item_menu(&me, &items, place, event, cx))
                .into_any_element()
        }));

        let mut rows = Vec::new();
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            let row: Vec<AnyElement> = tiles.by_ref().take(columns).collect();
            let gaps = columns - row.len();
            rows.push(
                div()
                    .flex()
                    .gap_3()
                    .children(
                        row.into_iter()
                            .map(|tile| div().flex_1().min_w_0().child(tile)),
                    )
                    .children((0..gaps).map(|_| div().flex_1()))
                    .into_any_element(),
            );
        }

        Some(
            div()
                .id("home-tiles")
                .role(Role::List)
                .aria_label(t!("home-shortcuts"))
                .flex()
                .flex_col()
                .gap_3()
                .children(rows)
                .into_any_element(),
        )
    }

    /// Quick picks as columns of song rows that scroll sideways like the shelves below, the
    /// only whole columns showing, skeleton columns while they are on their way.
    fn quick_picks(
        &mut self,
        width: Pixels,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let home = self.home.read(cx);
        let items = home.quick_picks();
        let loading = home.is_loading(cx) && items.is_empty();
        let narrowed = matches!(home.filter(), HomeFilter::Chip(_));
        let title = t!("home-quick-picks");

        if items.is_empty() && !loading {
            if narrowed {
                return div().into_any_element();
            }
            let vacancy = t!("home-quick-picks-empty");
            return div()
                .flex()
                .flex_col()
                .gap_3()
                .child(shelf_heading("home-picks-heading-0", title, cx))
                .child(
                    vacant(vacancy.clone(), cx)
                        .id("home-picks-vacancy")
                        .role(Role::Label)
                        .aria_value(vacancy),
                )
                .into_any_element();
        }

        let fit = (((width + RAIL_GAP) / (PICK_COLUMN + RAIL_GAP))
            .floor()
            .max(1.)) as usize;
        let column = ((width - RAIL_GAP * (fit - 1) as f32) / fit as f32)
            .floor()
            .max(PICK_COLUMN.min(width));
        let row = snapped(theme.metrics.list_row, window);
        let count = match loading {
            true => fit + 1,
            false => items.len().div_ceil(PICK_ROWS),
        };
        let me = cx.entity().downgrade();
        let notify: Rc<dyn Fn(&mut App)> = {
            let me = me.clone();
            Rc::new(move |cx| {
                me.update(cx, |_, cx| cx.notify()).ok();
            })
        };
        let playback = self.playback.clone();
        self.picks.sync();

        self.picks.render(
            RailSpec {
                tag: "home-picks",
                place: 0,
                title,
                count,
                tile: column,
                columns: match loading {
                    true => count,
                    false => fit,
                },
                tabs: None,
                tall: Some(row * PICK_ROWS as f32),
                lead: shelves::play_all("home-picks-play-all", &items, &self.playback)
                    .filter(|_| !loading)
                    .map(IntoElement::into_any_element),
            },
            window,
            cx,
            &notify,
            move |index, _, cx| {
                div()
                    .flex()
                    .flex_col()
                    .w(column)
                    .children((0..PICK_ROWS).map(|slot| {
                        let place = index * PICK_ROWS + slot;
                        match items.get(place) {
                            _ if loading => {
                                Card::skeleton(("home-picks-pending", place)).into_any_element()
                            }
                            Some(item) => {
                                let me = me.clone();
                                let opened = items.clone();
                                cards::listed(("quick-picks", place), item, &playback, cx)
                                    .aria_position_in_set(place + 1)
                                    .aria_size_of_set(items.len())
                                    .menu(move |event, _, cx| {
                                        open_item_menu(&me, &opened, place, event, cx)
                                    })
                                    .into_any_element()
                            }
                            None => div().flex_none().h(row).into_any_element(),
                        }
                    }))
                    .into_any_element()
            },
        )
    }

    /// The page home shows in place of its shelves: the No connection state the moment the
    /// network is gone, since every row here comes from the provider, and the reason its feed
    /// failed otherwise. Asking for the feed again is the retry, and it starts the pauses
    /// between tries over.
    fn failure(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let reason = match Network::lost(cx) {
            true => None,
            false => Some(self.home.read(cx).error()?.to_owned()),
        };
        let home = self.home.clone();

        Some(
            trouble::lost(
                "home-lost",
                t!("trouble-not-loaded"),
                reason.as_deref(),
                move |_, _, cx| {
                    home.update(cx, |home, cx| home.retry(cx));
                },
                cx,
            )
            .size_full()
            .into_any_element(),
        )
    }

    /// The scrolling page: the chip row, the greeting and tiles, Quick picks, then the provider's
    /// shelves.
    fn page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let available = cells::content_width(window, theme.metrics.inset * 2., cx);
        if (available - self.width).abs() >= STEADY {
            self.width = available;
        }

        let view = cx.entity();
        let picks = Lazy::new("home-quick-picks", move |window, cx| {
            view.update(cx, |this, cx| this.quick_picks(available, window, cx))
        });
        let sections = self.home.read(cx).sections();
        let feeding = self.home.read(cx).is_feeding();
        let width = self.width;
        let shelves = self
            .shelves
            .update(cx, |shelves, cx| match sections.is_empty() && feeding {
                true => shelves.pending(width, cx),
                false => vec![shelves.render(sections, Mode::Grid, width, window, cx)],
            });
        let chips = self.chips(cx);
        let greeting = self.greeting(cx);
        let tiles = self.tiles(window, cx);

        Scroller::new("home-page", &self.scrollbar)
            .hold()
            .bottom_inset(Chrome::bottom(cx))
            .top_inset(Chrome::top(cx))
            .py(theme.metrics.inset)
            .px(theme.metrics.inset + Chrome::margin(window, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_8()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .children(chips)
                            .child(greeting)
                            .children(tiles),
                    )
                    .child(ui::held("home-quick-picks", picks))
                    .children(shelves),
            )
            .into_any_element()
    }
}

impl Render for HomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.failure(cx) {
            Some(failure) => div()
                .id("home-failure")
                .role(Role::Alert)
                .size_full()
                .child(failure)
                .into_any_element(),
            None => self.page(window, cx),
        };
        let context_menu = self.context_menu.clone().map(|(item, position)| {
            let menu = item.menu(&self.menus, self.playback.clone(), false, cx);
            Popup::new(position, menu).on_close(cx.listener(|this, _, _, cx| {
                this.context_menu = None;
                cx.notify();
            }))
        });

        div()
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .child(div().relative().flex_1().min_h_0().child(content))
            .when_some(context_menu, |this, menu| this.child(menu))
    }
}

/// The cover a shelf item wears, whatever kind it is.
fn cover(item: &GenreItem) -> Option<&str> {
    match item {
        GenreItem::Playlist(playlist) => playlist.cover.as_deref(),
        GenreItem::Album(album) => album.cover.as_deref(),
        GenreItem::Genre(genre) => genre.cover.as_deref(),
        GenreItem::Track(track) => track.cover.as_deref(),
        GenreItem::Artist(artist) => artist.cover.as_deref(),
    }
}

fn open_item_menu(
    home: &WeakEntity<HomeView>,
    items: &Rc<Vec<GenreItem>>,
    place: usize,
    event: &MouseDownEvent,
    cx: &mut gpui::App,
) {
    let Some(item) = items.get(place).and_then(Item::of) else {
        return;
    };
    let Some(home) = home.upgrade() else {
        return;
    };
    home.update(cx, |this, cx| {
        this.menus.reset(cx);
        this.context_menu = Some((item, event.position));
        cx.notify();
    });
}

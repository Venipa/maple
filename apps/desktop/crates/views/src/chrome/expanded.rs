use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    Animation, AnimationExt as _, App, ClickEvent, Context, Entity, Global, Render, SharedString,
    StyleRefinement, Window, div, linear_color_stop, linear_gradient, px,
};
use i18n::t;
use input::ToggleFullscreen;
use router::{Destination, navigate};
use state::{Maple, Playback, Queue, SideTab};
use ui::{
    ActiveTheme as _, Artwork, Button, InlineLink, InlineLinks, Motion, Room, Text, ease_out_cubic,
    snapped,
};

use crate::chrome::related::RelatedPane;
use crate::chrome::video::{self, VideoPicture};
use crate::chrome::{Aside, Chrome, PlayerBar};

/// How much of the cover's colour the player's background takes at its brightest corner.
const TINT: f32 = 0.34;
/// The widest the cover and the queue column grow, and the gap between them, in logical pixels.
/// The pair is centred in the content area, so what is left over splits evenly on both sides.
const COVER_MAX: f32 = 560.;
const QUEUE_MAX: f32 = 620.;
const PAIR_GAP: f32 = 56.;
/// The share of the height the cover may take when the player stacks.
const STACKED_SHARE: f32 = 0.4;
/// How far below its place the player starts, as a share of its height, when it slides up.
const RISE: f32 = 0.12;
/// How far the fullscreen button sits in from the cover's bottom right corner.
const BUTTON_INSET: f32 = 8.;
/// How long the fullscreen button takes to fade in and out as the pointer meets the cover.
const BUTTON_FADE: std::time::Duration = std::time::Duration::from_millis(140);
/// The steps a cover larger than `COVER_MAX` is fetched in, in device pixels.
const EDGE_STEP: u32 = 256;

/// The views of the expanded player, in the order of its tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ExpandedTab {
    #[default]
    UpNext,
    Lyrics,
    Related,
}

/// Whether the expanded player is open and on which tab. The player bar's chevron and body, the
/// queue and lyrics shortcuts and Escape change it, and the workspace draws the player from it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Expanded {
    open: bool,
    tab: ExpandedTab,
}

impl Global for Expanded {}

impl Expanded {
    pub(crate) fn is_open(cx: &App) -> bool {
        cx.try_global::<Self>()
            .is_some_and(|expanded| expanded.open)
    }

    pub(crate) fn tab(cx: &App) -> ExpandedTab {
        cx.try_global::<Self>()
            .map(|expanded| expanded.tab)
            .unwrap_or_default()
    }

    /// Opens the player when it is closed and closes it when it is open, for the chevron and a
    /// click on the bar.
    pub(crate) fn toggle(cx: &mut App) {
        let now = Self::get(cx);
        cx.set_global(Self {
            open: !now.open,
            ..now
        });
    }

    /// Opens the player on `tab`, or closes it when it already shows that tab.
    pub(crate) fn show(tab: ExpandedTab, cx: &mut App) {
        let now = Self::get(cx);
        Self::set_folded(false, cx);
        cx.set_global(Self {
            open: !(now.open && now.tab == tab),
            tab,
        });
    }

    pub(crate) fn close(cx: &mut App) {
        let now = Self::get(cx);
        if now.open {
            cx.set_global(Self { open: false, ..now });
        }
    }

    /// Opens the player on `tab` and leaves it open when it already shows it.
    pub(crate) fn reveal(tab: ExpandedTab, cx: &mut App) {
        Self::set_folded(false, cx);
        cx.set_global(Self { open: true, tab });
    }

    /// Whether the tabs column is folded away, leaving the cover alone. It is remembered across
    /// closing the player and restarts; revealing a tab unfolds it again.
    pub(crate) fn folded(cx: &App) -> bool {
        Maple::global(cx).settings.read(cx).expanded_folded()
    }

    /// Folds the tabs column away, or brings it back, for the title bar's right-sidebar toggle.
    pub(crate) fn toggle_fold(cx: &mut App) {
        Self::set_folded(!Self::folded(cx), cx);
        // Setting the global again wakes the views that redraw on it.
        cx.set_global(Self::get(cx));
    }

    fn set_folded(folded: bool, cx: &mut App) {
        let settings = Maple::global(cx).settings.clone();
        settings.update(cx, |settings, cx| settings.set_expanded_folded(folded, cx));
    }

    fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}

/// The expanded player: the playing cover beside the Up next, Lyrics and Related tabs, drawn
/// over the content area on a background tinted from the cover.
pub(crate) struct ExpandedPlayer {
    playback: Entity<Playback>,
    up_next: Entity<Aside>,
    lyrics: Entity<Aside>,
    related: Entity<RelatedPane>,
    picture: Entity<VideoPicture>,
}

impl ExpandedPlayer {
    pub(crate) fn new(
        playback: Entity<Playback>,
        queue: Entity<Queue>,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = Maple::global(cx).settings.clone();
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe_global::<Expanded>(|_, cx| {
            // The picture is fetched and decoded only while the player is open.
            let open = shown(cx);
            Maple::global(cx)
                .video
                .clone()
                .update(cx, |video, cx| video.set_visible(open, cx));
            cx.notify();
        })
        .detach();
        let video = Maple::global(cx).video.clone();
        cx.observe(&video, |_, _, cx| cx.notify()).detach();
        let picture = cx.new(|cx| VideoPicture::new(false, cx));
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        let up_next = cx.new(|cx| {
            let mut aside = Aside::new(queue.clone(), playback.clone(), SideTab::Queue, cx);
            aside.expanded();
            aside
        });
        let related = cx.new(|cx| RelatedPane::new(playback.clone(), cx));
        let lyrics = cx.new(|cx| {
            let mut aside = Aside::new(queue, playback.clone(), SideTab::Lyrics, cx);
            aside.strip();
            aside
        });

        Self {
            playback,
            up_next,
            lyrics,
            related,
            picture,
        }
    }

    /// The cover with the track's title and artists under it.
    fn playing(
        &self,
        side: gpui::Pixels,
        enlarged: Option<(gpui::Pixels, gpui::Pixels)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = *cx.theme();
        let shown = self.playback.read(cx).shown_track(cx);
        let edge = cover_edge(side, window.scale_factor());
        let cover = shown
            .as_ref()
            .and_then(|track| track.cover.as_deref())
            .map(|cover| music::cover::enlarged(cover, edge));
        let side = snapped(side, window);
        let showing = Maple::global(cx).video.read(cx).showing();
        // The video takes the whole area when the tabs are folded, and the cover's square
        // otherwise. The move between them eases.
        let slot = match showing {
            true => {
                let to = enlarged.unwrap_or((side, side));
                self.picture.update(cx, |picture, cx| {
                    picture.resize(to, enlarged.is_some(), window, cx)
                })
            }
            false => {
                self.picture.update(cx, |picture, _| picture.rest());
                (side, side)
            }
        };
        let pictured = showing;
        let fade = window.use_keyed_state("expanded-cover-hover", cx, |_, _| {
            ui::HoverFade::new(BUTTON_FADE)
        });
        let lit = fade.update(cx, |fade, cx| fade.level(window, cx));

        div()
            .flex()
            .flex_col()
            .flex_none()
            .self_center()
            .items_center()
            .gap_4()
            .w(slot.0)
            .children(video::switch(cx))
            .child(
                div()
                    .id("expanded-cover")
                    .relative()
                    .w(slot.0)
                    .h(slot.1)
                    .on_hover(move |hovered, _, cx| fade.update(cx, |fade, _| fade.set(*hovered)))
                    .when(!pictured, |this| {
                        this.child(
                            div()
                                .id("expanded-artwork")
                                .role(Role::Button)
                                .aria_label(t!("video-play-pause"))
                                .cursor_pointer()
                                // A double click toggles twice before it opens fullscreen, so
                                // the play state comes out as it was.
                                .on_click(|event: &ClickEvent, window, cx| {
                                    let playback = Maple::global(cx).playback.clone();
                                    playback.update(cx, |playback, cx| playback.toggle_play(cx));
                                    if event.click_count() == 2 {
                                        window.dispatch_action(Box::new(ToggleFullscreen), cx);
                                    }
                                })
                                .child(Artwork::new(cover).size(side).corner_radius(theme.radius)),
                        )
                        // The button shows only while the pointer is over the cover.
                        .when(lit > 0., |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .opacity(lit)
                                    .right(px(BUTTON_INSET))
                                    .bottom(px(BUTTON_INSET))
                                    .rounded(
                                        (theme.radius - px(BUTTON_INSET)).max(gpui::Pixels::ZERO),
                                    )
                                    .bg(theme.overlay)
                                    .text_color(theme.overlay_foreground)
                                    .child(
                                        Button::new("expanded-fullscreen")
                                            .ghost()
                                            .small()
                                            .icon("icons/maximize.svg")
                                            .tooltip_above("player-open-fullscreen")
                                            .on_click(|_, window, cx| {
                                                cx.stop_propagation();
                                                window
                                                    .dispatch_action(Box::new(ToggleFullscreen), cx)
                                            }),
                                    ),
                            )
                        })
                    })
                    .when(showing, |this| this.child(self.picture.clone())),
            )
            .when_some(shown, |this, track| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .w_full()
                        .min_w_0()
                        .gap_1()
                        .text_align(gpui::TextAlign::Center)
                        .child(
                            div()
                                .id("expanded-title")
                                .role(Role::Label)
                                .aria_value(SharedString::from(track.name.clone()))
                                .w_full()
                                .truncate()
                                .text_size(theme.text(Text::Large))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(SharedString::from(track.name.clone())),
                        )
                        .child(
                            InlineLinks::new(
                                "expanded-artist",
                                track.artist_refs.iter().map(|artist| {
                                    InlineLink::new(
                                        artist.name.clone(),
                                        artist.id.clone().map(Into::into),
                                    )
                                }),
                                track.artists.clone(),
                                theme.muted_foreground,
                            )
                            .text_size(theme.text(Text::Body))
                            .justify_center()
                            .truncate()
                            .on_click(|id, cx| {
                                navigate(Destination::Artist(id), cx);
                            }),
                        ),
                )
            })
    }

    /// The view the current tab names.
    fn pane(&self, tab: ExpandedTab) -> gpui::AnyElement {
        let fill = StyleRefinement::default().size_full();
        match tab {
            ExpandedTab::UpNext => self.up_next.clone().cached(fill).into_any_element(),
            ExpandedTab::Lyrics => self.lyrics.clone().cached(fill).into_any_element(),
            ExpandedTab::Related => self.related.clone().into_any_element(),
        }
    }
}

impl Render for ExpandedPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let tab = shown_tab(cx);
        let content = Chrome::content(window, cx);
        let side_by_side = Chrome::room(window, cx).fits(Room::Roomy);
        let pad = theme.metrics.inset;
        // What is left of the window under the title bar and above the bar.
        let height = window.viewport_size().height
            - theme.metrics.title_bar
            - PlayerBar::height(window, cx)
            - pad * 2.;
        let folded = Expanded::folded(cx);
        // leave room under the cover for the title and artists
        let fits = height - theme.metrics.list_row * 2.;
        let cover = match (side_by_side, folded) {
            (false, _) => (content - pad * 2.)
                .min(height * STACKED_SHARE)
                .max(theme.metrics.cover),
            // Folded, the cover has the whole area to itself.
            (true, true) => (content - pad * 2.)
                .min(px(COVER_MAX))
                .min(fits)
                .max(theme.metrics.cover),
            (true, false) => px(COVER_MAX)
                .min((content - pad * 2. - px(PAIR_GAP)) * 0.45)
                .min(fits)
                .max(theme.metrics.cover),
        };
        // Folded, a video takes everything the cover's column has, letterboxed to its shape.
        let enlarged = (folded && Maple::global(cx).video.read(cx).showing())
            .then(|| ((content - pad * 2.).max(cover), fits.max(cover)));
        let bottom = Chrome::bottom(cx);
        let player = div()
            .id("expanded-player")
            .role(Role::Group)
            .aria_label(t!("player-expanded"))
            .absolute()
            .occlude()
            .top_0()
            .left_0()
            .right_0()
            .bottom(bottom)
            .flex()
            .when_else(
                side_by_side,
                |this| this.flex_row().gap(px(PAIR_GAP)).justify_center(),
                |this| {
                    this.flex_col()
                        .gap(pad)
                        .when(folded, |this| this.justify_center().items_center())
                },
            )
            .p(pad)
            .child(self.playing(cover, enlarged, window, cx))
            .when(!folded, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .min_h_0()
                        .map(|this| match side_by_side {
                            true => this.flex_1().max_w(px(QUEUE_MAX)),
                            false => this.flex_1(),
                        })
                        .child(div().flex_1().min_h_0().child(self.pane(tab))),
                )
            });

        match cx.reduce_motion() {
            true => player.into_any_element(),
            false => {
                let rise = window.viewport_size().height * RISE;
                player
                    .with_animation(
                        "expanded-rise",
                        Animation::new(Motion::Base.span()).with_easing(ease_out_cubic),
                        move |this, progress| {
                            let off = rise * (1. - progress);
                            this.top(off).bottom(bottom - off).opacity(progress)
                        },
                    )
                    .into_any_element()
            }
        }
    }
}

/// Whether the workspace draws the expanded player. Every style opens it, the Quiet bar included,
/// which gets the YouTube Music layout.
pub(crate) fn shown(cx: &App) -> bool {
    Expanded::is_open(cx)
}

/// The cover-tinted background of the open expanded player. The root draws it behind the whole
/// window, so the title bar, the sidebar and the player bar frost over it, and the player's own
/// view stays clear.
pub(crate) struct ExpandedWash {
    playback: Entity<Playback>,
}

impl ExpandedWash {
    pub(crate) fn new(playback: Entity<Playback>, cx: &mut Context<Self>) -> Self {
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        cx.observe(&Maple::global(cx).settings.clone(), |_, _, cx| cx.notify())
            .detach();
        cx.observe_global::<Expanded>(|_, cx| cx.notify()).detach();
        Self { playback }
    }
}

impl Render for ExpandedWash {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tint = self
            .playback
            .read(cx)
            .shown_track(cx)
            .and_then(|track| track.cover)
            .and_then(|cover| ui::cover_palette(&cover, cx))
            .and_then(|palette| palette.primary);
        let (Some(tint), true) = (tint, shown(cx)) else {
            return div().into_any_element();
        };
        let wash = div().absolute().inset_0().bg(linear_gradient(
            135.,
            linear_color_stop(tint.opacity(TINT), 0.),
            linear_color_stop(tint.opacity(0.), 0.75),
        ));
        match cx.reduce_motion() {
            true => wash.into_any_element(),
            false => wash
                .with_animation(
                    "expanded-wash",
                    Animation::new(Motion::Base.span()).with_easing(ease_out_cubic),
                    |this, progress| this.opacity(progress),
                )
                .into_any_element(),
        }
    }
}

/// The edge, in device pixels, a cover drawn `side` wide is fetched at. It stays at the widest
/// side-by-side cover and moves only in coarse steps above it, so resizing the window does not
/// fetch, and flash, a new image on every frame.
pub(crate) fn cover_edge(side: gpui::Pixels, scale: f32) -> u32 {
    let edge = (side * scale).ceil().as_f32() as u32;
    let floor = (COVER_MAX * scale).ceil() as u32;
    match edge <= floor {
        true => floor,
        false => edge.div_ceil(EDGE_STEP) * EDGE_STEP,
    }
}

/// The player's tab chips, each a pill with its icon and label, or the icon alone when
/// `compact`. The title bar holds them while the player is open.
pub(crate) fn tabs(compact: bool, cx: &App) -> impl IntoElement {
    let current = shown_tab(cx);
    let theme = cx.theme();
    let lyrics = Maple::global(cx).settings.read(cx).lyrics_enabled();
    let tabs = [
        (
            ExpandedTab::UpNext,
            "player-tab-up-next",
            "icons/list-music.svg",
            true,
        ),
        (
            ExpandedTab::Lyrics,
            "player-tab-lyrics",
            "icons/mic-vocal.svg",
            lyrics,
        ),
        (
            ExpandedTab::Related,
            "player-tab-related",
            "icons/radio.svg",
            true,
        ),
    ];
    div()
        .id("player-tabs")
        .role(Role::TabList)
        .aria_label(t!("player-expanded-tabs"))
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .children(
            tabs.into_iter()
                .filter(|(.., shown)| *shown)
                .map(|(tab, label, icon, _)| {
                    Button::new(label)
                        .small()
                        .icon(icon)
                        .map(|button| match compact {
                            true => button.tooltip(label),
                            false => button.label(i18n::lookup(label, None)),
                        })
                        .chip(tab == current, theme)
                        .on_click(move |_, _, cx| Expanded::reveal(tab, cx))
                }),
        )
}

/// The tab the player shows: Lyrics falls back to Up next while lyrics are turned off.
fn shown_tab(cx: &App) -> ExpandedTab {
    let tab = Expanded::tab(cx);
    match tab == ExpandedTab::Lyrics && !Maple::global(cx).settings.read(cx).lyrics_enabled() {
        true => ExpandedTab::UpNext,
        false => tab,
    }
}

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    Animation, AnimationExt as _, App, Context, Entity, Global, Render, SharedString,
    StyleRefinement, Window, div, linear_color_stop, linear_gradient, px,
};
use i18n::t;
use router::{Destination, navigate};
use state::{AppSettings, Maple, Playback, PlayerStyle, Queue, SideTab};
use ui::{
    ActiveTheme as _, Artwork, Button, InlineLink, InlineLinks, Motion, Room, Text, ease_out_cubic,
    snapped, vacant,
};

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
/// The width the Big cover style gives the queue column, the share of the content the Wide queue
/// cover takes, how strongly the immersive style washes the view with the cover colour and how
/// opaque its frosted queue panel is.
const BIG_QUEUE: f32 = 520.;
const WIDE_COVER_SHARE: f32 = 0.34;
const IMMERSIVE_TINT: f32 = 0.7;
const FROST: f32 = 0.55;
/// How far below its place the player starts, as a share of its height, when it slides up.
const RISE: f32 = 0.12;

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
    /// Whether the tabs column is folded away, leaving the cover alone. Opening the player or
    /// revealing a tab unfolds it again.
    folded: bool,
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
            folded: false,
            ..now
        });
    }

    /// Opens the player on `tab`, or closes it when it already shows that tab.
    pub(crate) fn show(tab: ExpandedTab, cx: &mut App) {
        let now = Self::get(cx);
        cx.set_global(Self {
            open: !(now.open && now.tab == tab),
            tab,
            folded: false,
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
        cx.set_global(Self {
            open: true,
            tab,
            folded: false,
        });
    }

    pub(crate) fn folded(cx: &App) -> bool {
        Self::get(cx).folded
    }

    /// Folds the tabs column away, or brings it back, for the title bar's right-sidebar toggle.
    pub(crate) fn toggle_fold(cx: &mut App) {
        let now = Self::get(cx);
        cx.set_global(Self {
            folded: !now.folded,
            ..now
        });
    }

    fn get(cx: &App) -> Self {
        cx.try_global::<Self>().copied().unwrap_or_default()
    }
}

/// The expanded player: the playing cover beside the Up next, Lyrics and Related tabs, drawn
/// over the content area on a background tinted from the cover.
pub(crate) struct ExpandedPlayer {
    playback: Entity<Playback>,
    settings: Entity<AppSettings>,
    up_next: Entity<Aside>,
    lyrics: Entity<Aside>,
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
        cx.observe_global::<Expanded>(|_, cx| cx.notify()).detach();
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        let up_next = cx.new(|cx| {
            let mut aside = Aside::new(queue.clone(), playback.clone(), SideTab::Queue, cx);
            aside.expanded();
            aside
        });
        let lyrics = cx.new(|cx| {
            let mut aside = Aside::new(queue, playback.clone(), SideTab::Lyrics, cx);
            aside.strip();
            aside
        });

        Self {
            playback,
            settings,
            up_next,
            lyrics,
        }
    }

    /// The tab chips, each a pill with its icon and label.
    fn tabs(&self, current: ExpandedTab, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let lyrics = self.settings.read(cx).lyrics_enabled();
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
                            .label(i18n::lookup(label, None))
                            .chip(tab == current, theme)
                            .on_click(move |_, _, cx| Expanded::reveal(tab, cx))
                    }),
            )
    }

    /// The cover with the track's title and artists under it.
    fn playing(&self, side: gpui::Pixels, window: &Window, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let shown = self.playback.read(cx).shown_track(cx);
        let edge = (side * window.scale_factor()).ceil().as_f32() as u32;
        let cover = shown
            .as_ref()
            .and_then(|track| track.cover.as_deref())
            .map(|cover| music::cover::enlarged(cover, edge));
        let side = snapped(side, window);

        div()
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .gap_4()
            .w(side)
            .child(
                div()
                    .id("expanded-artwork")
                    .role(Role::Image)
                    .aria_label(t!("fullscreen-artwork"))
                    .child(Artwork::new(cover).size(side).corner_radius(theme.radius)),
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
    fn pane(&self, tab: ExpandedTab, cx: &App) -> gpui::AnyElement {
        let fill = StyleRefinement::default().size_full();
        match tab {
            ExpandedTab::UpNext => self.up_next.clone().cached(fill).into_any_element(),
            ExpandedTab::Lyrics => self.lyrics.clone().cached(fill).into_any_element(),
            ExpandedTab::Related => vacant(t!("player-related-empty"), cx)
                .id("player-related-empty")
                .role(Role::Label)
                .aria_value(t!("player-related-empty"))
                .flex_1()
                .into_any_element(),
        }
    }
}

impl Render for ExpandedPlayer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let tab = Expanded::tab(cx);
        let tab = match tab == ExpandedTab::Lyrics && !self.settings.read(cx).lyrics_enabled() {
            true => ExpandedTab::UpNext,
            false => tab,
        };
        let content = Chrome::content(window, cx);
        let side_by_side = Chrome::room(window, cx).fits(Room::Roomy);
        let pad = theme.metrics.inset;
        // What is left of the window under the title bar and above the bar.
        let height = window.viewport_size().height
            - theme.metrics.title_bar
            - PlayerBar::height(window, cx)
            - pad * 2.;
        let folded = Expanded::folded(cx);
        let style = self.settings.read(cx).player_style();
        let immersive = style == PlayerStyle::Immersive;
        let big = style == PlayerStyle::BigCover;
        let columns = matches!(style, PlayerStyle::WideQueue | PlayerStyle::Immersive);
        self.up_next
            .update(cx, |aside, cx| aside.set_columns(columns, cx));
        // leave room under the cover for the title and artists
        let fits = height - theme.metrics.list_row * 2.;
        let cover = match (side_by_side, style) {
            (false, _) => (content - pad * 2.)
                .min(height * STACKED_SHARE)
                .max(theme.metrics.cover),
            // Folded, the cover has the whole area to itself.
            (true, _) if folded => (content - pad * 2.)
                .min(px(COVER_MAX))
                .min(fits)
                .max(theme.metrics.cover),
            (true, PlayerStyle::WideQueue | PlayerStyle::Immersive) => px(COVER_MAX)
                .min(content * WIDE_COVER_SHARE)
                .min(fits)
                .max(theme.metrics.cover),
            (true, PlayerStyle::BigCover) => (content - pad * 2. - px(BIG_QUEUE) - px(PAIR_GAP))
                .min(fits)
                .max(theme.metrics.cover),
            (true, _) => px(COVER_MAX)
                .min((content - pad * 2. - px(PAIR_GAP)) * 0.45)
                .min(fits)
                .max(theme.metrics.cover),
        };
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
                |this| {
                    this.flex_row().gap(px(PAIR_GAP)).when(
                        folded || !matches!(style, PlayerStyle::WideQueue | PlayerStyle::Immersive),
                        |this| this.justify_center(),
                    )
                },
                |this| {
                    this.flex_col()
                        .gap(pad)
                        .when(folded, |this| this.justify_center().items_center())
                },
            )
            .p(pad)
            .child(match big && side_by_side {
                true => div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .justify_center()
                    .child(self.playing(cover, window, cx))
                    .into_any_element(),
                false => self.playing(cover, window, cx).into_any_element(),
            })
            .when(!folded, |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .min_h_0()
                        .gap_3()
                        .map(|this| match (side_by_side, big) {
                            (true, true) => this.flex_none().w(px(BIG_QUEUE)),
                            (true, false) if !columns => this.flex_1().max_w(px(QUEUE_MAX)),
                            _ => this.flex_1(),
                        })
                        .when(immersive, |this| {
                            this.p(pad)
                                .rounded(theme.radius)
                                .border_1()
                                .border_color(theme.border)
                                .bg(theme.background.opacity(FROST))
                        })
                        .child(self.tabs(tab, cx))
                        .child(div().flex_1().min_h_0().child(self.pane(tab, cx))),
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
        // The immersive style has no image blur to draw from, so the cover's colour floods the
        // whole view instead of a corner.
        let (strength, reach) = match Maple::global(cx).settings.read(cx).player_style() {
            PlayerStyle::Immersive => (IMMERSIVE_TINT, 1.),
            _ => (TINT, 0.75),
        };
        let wash = div().absolute().inset_0().bg(linear_gradient(
            135.,
            linear_color_stop(tint.opacity(strength), 0.),
            linear_color_stop(tint.opacity(0.), reach),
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

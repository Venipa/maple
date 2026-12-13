use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    Animation, AnimationExt as _, App, ClickEvent, Context, Entity, Global, Render, SharedString,
    StyleRefinement, Window, div, linear_color_stop, linear_gradient, px, svg,
};
use i18n::t;
use input::ToggleImmersive;
use router::{Destination, navigate};
use state::{Maple, Playback, Queue, SideTab};
use ui::{
    ActiveTheme as _, Artwork, Button, InlineLink, InlineLinks, Motion, Room, Text, ease_out_cubic,
    snapped,
};

use crate::chrome::related::RelatedPane;
use crate::chrome::video::{self, VideoPicture};
use crate::chrome::{Aside, Chrome, ImmersiveStage, PlayerBar};

/// How much of the cover's colour the player's background takes at its brightest corner.
const TINT: f32 = 0.34;
/// How much of the page colour the open player lays over the page it frosts, with blur on.
const PAGE_FILL: f32 = 0.85;
/// The widest the cover and the queue column grow, and the gap between them, in logical pixels.
/// The pair is centred in the content area, so what is left over splits evenly on both sides.
const COVER_MAX: f32 = 560.;
const QUEUE_MAX: f32 = 620.;
const PAIR_GAP: f32 = 56.;
/// The share of the height the cover may take when the player stacks.
const STACKED_SHARE: f32 = 0.4;
/// How far below its place the player starts, as a share of its height, when it slides up.
const RISE: f32 = 0.12;
/// How far the Immersive button sits in from the cover's bottom right corner.
const BUTTON_INSET: f32 = 8.;
/// How long the Immersive button takes to fade in and out as the pointer meets the cover.
const BUTTON_FADE: std::time::Duration = std::time::Duration::from_millis(140);
/// How long the play or pause badge a click on the cover shows takes to grow and fade away.
const CUE_SPAN: std::time::Duration = std::time::Duration::from_millis(600);
/// The badge's size as it appears, and how much larger it grows while it fades.
const CUE: gpui::Pixels = px(72.);
const CUE_GROW: f32 = 0.3;
/// The steps a cover larger than `COVER_MAX` is fetched in, in device pixels.
const EDGE_STEP: u32 = 256;
/// The line under the shown tab.
const TAB_LINE: gpui::Pixels = px(2.);

/// The views of the expanded player, in the order of its tabs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ExpandedTab {
    #[default]
    UpNext,
    Lyrics,
    Related,
}

/// Whether the expanded player is open, on which tab, and whether it is Immersive. The player
/// bar's chevron and body, the queue and lyrics shortcuts and Escape change it, and the
/// workspace draws the player from it.
#[derive(Clone, Copy, Default)]
pub(crate) struct Expanded {
    open: bool,
    tab: ExpandedTab,
    /// When the player last closed, so it can sink away over the page for one motion span.
    closed: Option<std::time::Instant>,
    /// Whether the player fills the window over the moving background, with the sidebar, title
    /// bar and player bar faded away and the transport in a dock that hides itself.
    immersive: bool,
    /// When Immersive last came or went, which the chrome fades in and out by.
    turned: Option<std::time::Instant>,
    /// What Immersive shows beside the cover, picked in its corner: nothing for the artwork
    /// alone, which it opens on.
    view: Option<ExpandedTab>,
}

impl Global for Expanded {}

impl Expanded {
    pub(crate) fn is_open(cx: &App) -> bool {
        cx.try_global::<Self>()
            .is_some_and(|expanded| expanded.open)
    }

    /// Whether the closed player is still sinking away over the page, which the workspace keeps
    /// drawing it for.
    pub(crate) fn leaving(cx: &App) -> bool {
        !Self::is_open(cx)
            && !cx.reduce_motion()
            && Self::get(cx)
                .closed
                .is_some_and(|closed| closed.elapsed() < Motion::Base.span())
    }

    /// Whether the open player is Immersive.
    pub(crate) fn immersive(cx: &App) -> bool {
        Self::get(cx).immersive
    }

    /// How far the chrome has faded since Immersive last came or went, from 0 as it turned to 1
    /// once it is done. Reduced motion lands at once.
    pub(crate) fn turning(cx: &App) -> f32 {
        match (cx.reduce_motion(), Self::get(cx).turned) {
            (false, Some(turned)) => {
                (turned.elapsed().as_secs_f32() / Motion::Base.span().as_secs_f32()).min(1.)
            }
            _ => 1.,
        }
    }

    /// Enters Immersive, opening the player first when it is closed, or steps back to the
    /// plain player when it is already Immersive. For the Immersive button and its shortcut.
    pub(crate) fn toggle_immersive(cx: &mut App) {
        let now = Self::get(cx);
        let immersive = !now.immersive;
        if immersive {
            Self::set(true, now.tab, cx);
            crate::layers::raise(crate::layers::Layer::Immersive, cx);
        }
        cx.set_global(Self {
            immersive,
            turned: Some(std::time::Instant::now()),
            view: None,
            ..Self::get(cx)
        });
    }

    /// Escape on the player: it leaves Immersive first and closes the player after.
    pub(crate) fn step_back(cx: &mut App) {
        match Self::immersive(cx) {
            true => Self::toggle_immersive(cx),
            false => Self::close(cx),
        }
    }

    /// What Immersive shows beside the cover: nothing for the artwork alone.
    pub(crate) fn view(cx: &App) -> Option<ExpandedTab> {
        Self::get(cx).view
    }

    /// Shows `view` beside the cover in Immersive, or the artwork alone for nothing.
    pub(crate) fn set_view(view: Option<ExpandedTab>, cx: &mut App) {
        cx.set_global(Self {
            view,
            ..Self::get(cx)
        });
        cx.refresh_windows();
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
        Self::set(!now.open, now.tab, cx);
    }

    /// Opens the player on `tab`, or closes it when it already shows that tab.
    pub(crate) fn show(tab: ExpandedTab, cx: &mut App) {
        let now = Self::get(cx);
        Self::set_folded(false, cx);
        Self::set(!(now.open && now.tab == tab), tab, cx);
    }

    /// Opens the player on the tab it last showed, for a file opened from a file manager.
    pub(crate) fn open(cx: &mut App) {
        let now = Self::get(cx);
        Self::set(true, now.tab, cx);
    }

    pub(crate) fn close(cx: &mut App) {
        let now = Self::get(cx);
        if now.open {
            Self::set(false, now.tab, cx);
        }
    }

    /// Opens the player on `tab` and leaves it open when it already shows it.
    pub(crate) fn reveal(tab: ExpandedTab, cx: &mut App) {
        Self::set_folded(false, cx);
        Self::set(true, tab, cx);
    }

    /// Sets the player open or closed on `tab`, noting when an open one closes. Closing leaves
    /// Immersive too.
    fn set(open: bool, tab: ExpandedTab, cx: &mut App) {
        let now = Self::get(cx);
        let closed = match (now.open, open) {
            (true, false) => Some(std::time::Instant::now()),
            _ => now.closed,
        };
        if open && !now.open {
            crate::layers::raise(crate::layers::Layer::Expanded, cx);
        }
        let immersive = open && now.immersive;
        let turned = match immersive == now.immersive {
            true => now.turned,
            false => Some(std::time::Instant::now()),
        };
        cx.set_global(Self {
            open,
            tab,
            closed,
            immersive,
            turned,
            view: now.view,
        });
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
    /// When a click on the cover last played or paused, and whether it now plays.
    cue: Option<(std::time::Instant, bool)>,
    /// What the open player last laid itself out by, which it keeps while it sinks away, so
    /// the page's sidebars and bars coming back under it never move it on the way out.
    held: Option<Held>,
}

/// What the expanded player lays itself out by.
#[derive(Clone, Copy)]
struct Held {
    tab: ExpandedTab,
    content: gpui::Pixels,
    immersive: bool,
    folded: bool,
    top: gpui::Pixels,
    bottom: gpui::Pixels,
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
            cue: None,
            held: None,
        }
    }

    /// The badge a click on the cover leaves in its middle: the play or pause it just did,
    /// growing a little as it fades away. Gone once it has faded.
    fn cue(&self, window: &mut Window, cx: &App) -> Option<impl IntoElement + use<>> {
        let theme = *cx.theme();
        let (since, playing) = self.cue?;
        let at = since.elapsed().as_secs_f32() / CUE_SPAN.as_secs_f32();
        if at >= 1. {
            return None;
        }
        window.request_animation_frame();
        let eased = ease_out_cubic(at);
        let grow = match cx.reduce_motion() {
            true => 0.,
            false => eased,
        };
        let size = CUE * (1. + CUE_GROW * grow);
        let icon = match playing {
            true => "icons/play-filled.svg",
            false => "icons/pause-filled.svg",
        };
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(size)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .bg(theme.overlay)
                        .opacity(1. - eased)
                        .child(
                            svg()
                                .path(icons::path(icon))
                                .size(size * 0.4)
                                .text_color(theme.overlay_foreground),
                        ),
                ),
        )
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
                                // A double click toggles twice before it toggles Immersive,
                                // so the play state comes out as it was.
                                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                                    let playing = this.playback.update(cx, |playback, cx| {
                                        playback.toggle_play(cx);
                                        playback.wants_playing()
                                    });
                                    this.cue = Some((std::time::Instant::now(), playing));
                                    cx.notify();
                                    if event.click_count() == 2 {
                                        window.dispatch_action(Box::new(ToggleImmersive), cx);
                                    }
                                }))
                                .child(Artwork::new(cover).size(side).corner_radius(theme.radius)),
                        )
                        .children(self.cue(window, cx))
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
                                        Button::new("expanded-immersive")
                                            .ghost()
                                            .small()
                                            .icon(match Expanded::immersive(cx) {
                                                true => "icons/minimize.svg",
                                                false => "icons/maximize.svg",
                                            })
                                            .tooltip_above(match Expanded::immersive(cx) {
                                                true => "player-immersive-leave",
                                                false => "player-immersive",
                                            })
                                            .on_click(|_, window, cx| {
                                                cx.stop_propagation();
                                                window
                                                    .dispatch_action(Box::new(ToggleImmersive), cx)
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
        let leaving = Expanded::leaving(cx);
        let held = match (leaving, self.held) {
            (true, Some(held)) => held,
            _ => Held {
                tab: shown_tab(cx),
                content: Chrome::content(window, cx),
                immersive: Expanded::immersive(cx),
                // Immersive keeps its own view, picked in its corner, and opens on the artwork
                // alone.
                folded: match Expanded::immersive(cx) {
                    true => Expanded::view(cx).is_none(),
                    false => Expanded::folded(cx),
                },
                top: Chrome::top(cx),
                bottom: Chrome::bottom(cx),
            },
        };
        self.held = Some(held);
        let Held {
            tab,
            content,
            immersive,
            folded,
            top,
            bottom,
        } = held;
        let side_by_side = Room::of(content).fits(Room::Roomy);
        let pad = theme.metrics.inset;
        // What is left of the window under the title bar and above the bar, or the dock in
        // Immersive.
        let floor = match immersive {
            true => ImmersiveStage::dock_height(cx),
            false => PlayerBar::height(window, cx),
        };
        let height = window.viewport_size().height - theme.metrics.title_bar - floor - pad * 2.;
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
        let player = div()
            .id("expanded-player")
            .role(Role::Group)
            .aria_label(t!("player-expanded"))
            .absolute()
            // A player sinking away lets the page under it take the pointer at once. Immersive
            // has no page under it, and the pointer has to reach the stage to wake its dock.
            .when(!leaving && !immersive, |this| this.occlude())
            .top(top)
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
                        .gap(theme.metrics.pad)
                        // Immersive picks its view in its corner instead.
                        .when(!immersive, |this| this.child(tabs(cx)))
                        .child(div().flex_1().min_h_0().child(self.pane(tab))),
                )
            });

        let rise = window.viewport_size().height * RISE;
        let player = match (cx.reduce_motion(), leaving) {
            (true, _) => player.into_any_element(),
            // Closing runs the opening backwards: the player sinks and fades over the page.
            (false, true) => player
                .with_animation(
                    "expanded-sink",
                    Animation::new(Motion::Base.span()).with_easing(ease_out_cubic),
                    move |this, progress| {
                        let off = rise * progress;
                        this.top(top + off)
                            .bottom(bottom - off)
                            .opacity(1. - progress)
                    },
                )
                .into_any_element(),
            // Entering or leaving Immersive rises the player again over the chrome fading.
            (false, false) => player
                .with_animation(
                    match immersive {
                        true => "expanded-rise-immersive",
                        false => "expanded-rise",
                    },
                    Animation::new(Motion::Base.span()).with_easing(ease_out_cubic),
                    move |this, progress| {
                        let off = rise * (1. - progress);
                        this.top(top + off).bottom(bottom - off).opacity(progress)
                    },
                )
                .into_any_element(),
        };
        // With blur on, the page stays drawn under the player and shows through a frosted fill.
        if !frosted(immersive, cx) {
            return player;
        }
        let fill = div()
            .absolute()
            .inset_0()
            .bg(theme.background.opacity(PAGE_FILL))
            .backdrop_blur(ui::BAR_BLUR)
            .when(!leaving, |this| this.occlude())
            .when_some(wash_tint(&self.playback, cx), |this, tint| {
                this.child(div().absolute().inset_0().bg(wash(tint)))
            });
        let fill = match (cx.reduce_motion(), leaving) {
            (true, _) => fill.into_any_element(),
            (false, true) => fill
                .with_animation(
                    "expanded-fill-sink",
                    Animation::new(Motion::Base.span()).with_easing(ease_out_cubic),
                    |this, progress| this.opacity(1. - progress),
                )
                .into_any_element(),
            (false, false) => fill
                .with_animation(
                    "expanded-fill-rise",
                    Animation::new(Motion::Base.span()).with_easing(ease_out_cubic),
                    |this, progress| this.opacity(progress),
                )
                .into_any_element(),
        };
        div()
            .absolute()
            .inset_0()
            .child(fill)
            .child(player)
            .into_any_element()
    }
}

/// Whether the open player frosts over the page rather than hiding it: only with the blur
/// setting on, and never in Immersive, which has its own background.
pub(crate) fn frosted(immersive: bool, cx: &App) -> bool {
    ui::blurring(cx) && !immersive
}

/// The cover's tint as the wash draws it: strongest at the top left, gone by three quarters.
fn wash(tint: gpui::Hsla) -> gpui::Background {
    linear_gradient(
        135.,
        linear_color_stop(tint.opacity(TINT), 0.),
        linear_color_stop(tint.opacity(0.), 0.75),
    )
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

/// The cover's tint the wash is drawn in, once the cover's palette is known.
fn wash_tint(playback: &Entity<Playback>, cx: &App) -> Option<gpui::Hsla> {
    playback
        .read(cx)
        .shown_track(cx)
        .and_then(|track| track.cover)
        .and_then(|cover| ui::cover_palette(&cover, cx))
        .and_then(|palette| palette.primary)
}

/// The colour the open player's wash shows along the window's top left, where the sidebar runs
/// under the title bar, for the haze there to darken towards. The theme's background while
/// there is no wash.
pub(crate) fn wash_top(playback: &Entity<Playback>, cx: &App) -> gpui::Hsla {
    let background = cx.theme().background;
    match wash_tint(playback, cx) {
        Some(tint) => background.blend(tint.opacity(TINT)),
        None => background,
    }
}

impl Render for ExpandedWash {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tint = wash_tint(&self.playback, cx);
        let (Some(tint), true) = (tint, shown(cx)) else {
            return div().into_any_element();
        };
        let wash = div().absolute().inset_0().bg(wash(tint));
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

/// The player's tabs at the head of its side column: plain labels, the shown one bright over a
/// short line, so nothing boxed sits over the cover's wash.
fn tabs(cx: &App) -> impl IntoElement {
    let current = shown_tab(cx);
    let theme = cx.theme();
    let lyrics = Maple::global(cx).settings.read(cx).lyrics_enabled();
    let tabs = [
        (ExpandedTab::UpNext, "player-tab-up-next", true),
        (ExpandedTab::Lyrics, "player-tab-lyrics", lyrics),
        (ExpandedTab::Related, "player-tab-related", true),
    ];
    div()
        .id("player-tabs")
        .role(Role::TabList)
        .aria_label(t!("player-expanded-tabs"))
        .flex()
        .flex_none()
        .gap_1()
        .children(
            tabs.into_iter()
                .filter(|(.., shown)| *shown)
                .map(|(tab, label, _)| {
                    let on = tab == current;
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            Button::new(label)
                                .ghost()
                                .backgroundless()
                                .tab()
                                .selected(on)
                                .label(i18n::lookup(label, None))
                                .text_color(match on {
                                    true => theme.foreground,
                                    false => theme.muted_foreground,
                                })
                                // one weight for all, so the current tab never changes width
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .on_click(move |_, _, cx| Expanded::reveal(tab, cx)),
                        )
                        .child(
                            div()
                                .h(TAB_LINE)
                                .mx(theme.metrics.pad)
                                .rounded(TAB_LINE / 2.)
                                .when(on, |line| line.bg(theme.foreground)),
                        )
                }),
        )
}

/// The tab the player shows: Lyrics falls back to Up next while lyrics are turned off.
pub(crate) fn shown_tab(cx: &App) -> ExpandedTab {
    let tab = match Expanded::view(cx) {
        Some(view) if Expanded::immersive(cx) => view,
        _ => Expanded::tab(cx),
    };
    match tab == ExpandedTab::Lyrics && !Maple::global(cx).settings.read(cx).lyrics_enabled() {
        true => ExpandedTab::UpNext,
        false => tab,
    }
}

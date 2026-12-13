use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Div, Hsla, Pixels, Window, div, relative};
use i18n::t;
use state::{PlayerBarLayout, PlayerStyle, YouTubeBarLayout};
use ui::{ActiveTheme as _, OptionCard, SeekStyle};

use super::rows::{Announced as _, grid, segmented};
use super::{Group, SettingsView, Slot};

impl SettingsView {
    /// The Player bar page: layout cards, the bar's material and its clock.
    pub(super) fn player_bar_groups(&self) -> Vec<Group> {
        vec![
            Group::untitled().rows([Slot::PlayerStyle]),
            Group::new("settings-player-bar-layout").cards(Slot::PlayerBarLayout),
            Group::new("settings-player-bar-surface").rows([Slot::PlayerBarTransparent]),
            Group::new("settings-seek").rows([Slot::SeekStyle]),
            Group::new("settings-player-bar-time").rows([Slot::PlayerBarTimeLeft]),
        ]
    }

    /// The choice between the YouTube Music player and Quiet, which keeps the classic bar and
    /// the full-window view. The layout cards below follow it.
    pub(super) fn player_style_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.settings.read(cx).player_style();
        let choices = segmented(
            "player-style",
            PlayerStyle::ALL.map(|style| (style, i18n::lookup(style.key(), None))),
            current,
            cx.listener(|this, style: &PlayerStyle, _, cx| {
                let style = *style;
                this.settings
                    .update(cx, |settings, cx| settings.set_player_style(style, cx));
                cx.notify();
            }),
        );

        self.row(
            t!("settings-player-style"),
            choices.name(t!("settings-player-style")).into_any_element(),
        )
    }

    /// The look of the seek bars in the player bar and the expanded player and Immersive.
    pub(super) fn seek_style_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.settings.read(cx).seek_style();
        let choices = segmented(
            "seek-style",
            SeekStyle::ALL.map(|style| (style, style.label())),
            current,
            cx.listener(|this, style: &SeekStyle, _, cx| {
                let style = *style;
                this.settings
                    .update(cx, |settings, cx| settings.set_seek_style(style, cx));
                cx.notify();
            }),
        );

        self.row(
            t!("settings-seek-style"),
            choices.name(t!("settings-seek-style")).into_any_element(),
        )
    }

    pub(super) fn player_bar_time_left_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).player_bar_time_left();
        super::rows::switch_row(
            "player-bar-time-left",
            t!("settings-player-bar-time-left"),
            on,
            cx,
        )
        .detail(t!("settings-player-bar-time-left-detail"))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings.update(cx, |settings, cx| {
                settings.set_player_bar_time_left(!on, cx);
            });
        }))
        .into_any_element()
    }

    /// The layouts of the chosen player style, as miniatures. Quiet's share the saved choice with
    /// the workspace's player bar; YouTube Music has the one layout for now, always chosen.
    pub(super) fn player_bar_cards(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.settings.read(cx).player_bar_layout();
        let transparent = self.settings.read(cx).player_bar_translucent();
        let height = cx.theme().metrics.list_row * 1.6;
        if self.settings.read(cx).player_style() == PlayerStyle::YouTubeMusic {
            let chosen = self.settings.read(cx).youtube_bar_layout();
            let count = YouTubeBarLayout::ALL.len();
            return grid(count as u16, window, cx)
                .children(
                    YouTubeBarLayout::ALL
                        .into_iter()
                        .enumerate()
                        .map(|(place, layout)| {
                            OptionCard::new(layout.id())
                                .choice(
                                    i18n::lookup(layout.key(), None),
                                    layout == chosen,
                                    place,
                                    count,
                                )
                                .thumb_height(height)
                                .thumb(sketch(Err(layout), transparent, height, cx))
                                .label(i18n::lookup(layout.key(), None))
                                .selected(layout == chosen)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.settings.update(cx, |settings, cx| {
                                        settings.set_youtube_bar_layout(layout, cx);
                                    });
                                }))
                        }),
                )
                .into_any_element();
        }
        grid(PlayerBarLayout::ALL.len() as u16, window, cx)
            .children(
                PlayerBarLayout::ALL
                    .into_iter()
                    .enumerate()
                    .map(|(place, layout)| {
                        OptionCard::new(layout.id())
                            .choice(
                                i18n::lookup(layout.key(), None),
                                layout == chosen,
                                place,
                                PlayerBarLayout::ALL.len(),
                            )
                            .thumb_height(height)
                            .thumb(sketch(Ok(layout), transparent, height, cx))
                            .label(i18n::lookup(layout.key(), None))
                            .selected(layout == chosen)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.update(cx, |settings, cx| {
                                    settings.set_player_bar_layout(layout, cx);
                                });
                            }))
                    }),
            )
            .into_any_element()
    }

    /// Explains that transparency also moves the page behind the player bar. The switch stands
    /// off and held while Blur UI is off, since the bar cannot be see-through without it.
    pub(super) fn player_bar_transparent_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.settings.read(cx);
        let on = settings.player_bar_transparent();
        let blur = settings.blur();
        super::rows::switch_row(
            "player-bar-transparent",
            t!("settings-player-bar-transparent"),
            on && blur,
            cx,
        )
        .disabled(!blur)
        .detail(match blur {
            true => t!("settings-player-bar-transparent-detail"),
            false => t!("settings-player-bar-transparent-needs-blur"),
        })
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings.update(cx, |settings, cx| {
                settings.set_player_bar_transparent(!on, cx);
            });
        }))
        .into_any_element()
    }
}

/// A still miniature of a page and its player bar, `height` tall: one of Quiet's layouts, or with
/// `Err` one of the YouTube Music bar's. The page is placed in proportions of the thumbnail and the bar
/// in flex rows sized from `height`, so the bar's pieces stay centred on one line whatever width
/// the settings column gives the card.
fn sketch(
    layout: Result<PlayerBarLayout, YouTubeBarLayout>,
    transparent: bool,
    height: Pixels,
    cx: &App,
) -> Div {
    let theme = *cx.theme();
    // the YouTube Music bars draw round buttons; Material keeps its connected group
    let round = matches!(layout, Err(ytm) if ytm != YouTubeBarLayout::Material);
    let radius = theme.radius * 0.25;
    let ink = theme.foreground.opacity(0.6);
    let muted = theme.muted_foreground.opacity(0.4);
    let bar = height
        * match layout {
            Ok(PlayerBarLayout::Compact) => 0.26,
            _ => 0.44,
        };
    let gap = height * 0.06;
    let title = height * 0.035;
    let line = height * 0.025;

    let cover = div()
        .flex_none()
        .size(bar * 0.7)
        .rounded(radius)
        .bg(theme.primary.opacity(0.6));
    let details = |centered: bool| {
        div()
            .flex()
            .flex_col()
            .when(centered, |this| this.items_center())
            .gap(title)
            .child(stroke(0.8, title, ink, radius))
            .child(stroke(0.55, line, muted, radius))
    };
    let seek = div()
        .relative()
        .w_full()
        .h(line)
        .rounded(radius)
        .bg(muted)
        .child(
            div()
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(relative(0.4))
                .rounded(radius)
                .bg(ink),
        );
    let sound = |width: f32| {
        div()
            .flex()
            .justify_end()
            .child(stroke(width, line, muted, radius))
    };

    let panel = div()
        .absolute()
        .bottom_0()
        .w_full()
        .h(bar)
        .flex()
        .items_center()
        .gap(gap)
        .px(gap)
        .border_t_1()
        .border_color(theme.border)
        .map(|panel| match transparent {
            true => ui::popover_surface(panel, cx),
            false => panel.bg(theme.secondary),
        });
    let panel = match layout {
        // The seek line runs along the top edge, the transport sits at the start and the song,
        // with its like buttons, in the middle.
        Err(YouTubeBarLayout::Ytm2025) => panel
            .border_color(gpui::transparent_black())
            .child(div().absolute().top_0().left_0().w_full().child(seek))
            .child(transport(height, round, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(gap)
                    .child(cover)
                    .child(details(false).w(relative(0.3)))
                    .child(transport(height, round, cx)),
            )
            .child(sound(0.5).w(relative(0.2))),
        // The song at the start, the transport in the middle and the tools at the end; the
        // floating bar keeps clear of the edges and the Material sheet rounds its top.
        Err(ytm) => panel
            .border_color(gpui::transparent_black())
            .map(|panel| match ytm {
                YouTubeBarLayout::Floating => panel
                    .bottom(gap)
                    .w_auto()
                    .left(gap)
                    .right(gap)
                    .rounded(radius * 4.),
                YouTubeBarLayout::Material => panel.rounded_t(radius * 4.),
                _ => panel,
            })
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .px(gap)
                    .child(seek),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(gap)
                    .child(cover)
                    .child(details(false).flex_1().min_w_0()),
            )
            .child(transport(height, round, cx))
            .child(sound(0.5).flex_1()),
        Ok(PlayerBarLayout::Classic) => panel
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(gap)
                    .child(cover)
                    .child(details(false).flex_1().min_w_0()),
            )
            .child(
                div()
                    .w(relative(0.3))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(gap * 0.6)
                    .child(transport(height, round, cx))
                    .child(seek),
            )
            .child(sound(0.5).flex_1()),
        Ok(PlayerBarLayout::Centered) => panel
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(gap)
                    .child(cover)
                    .child(transport(height, round, cx)),
            )
            .child(
                div()
                    .w(relative(0.3))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(gap * 0.6)
                    .child(details(true).w_full())
                    .child(seek),
            )
            .child(sound(0.5).flex_1()),
        Ok(PlayerBarLayout::Compact) => panel
            .child(cover)
            .child(details(false).w(relative(0.14)))
            .child(transport(height, round, cx))
            .child(div().flex_1().child(seek))
            .child(sound(1.).w(relative(0.12))),
    };

    div()
        .relative()
        .size_full()
        .bg(theme.background)
        .child(tile([0.05, 0.10, 0.35, 0.05], muted, radius))
        .children((0..4).map(|index| {
            tile(
                [0.05 + index as f32 * 0.24, 0.28, 0.18, 0.46],
                theme.primary.opacity(0.15),
                radius,
            )
        }))
        .child(panel)
}

/// One block of the page behind the bar, placed in proportions of the thumbnail.
fn tile([left, top, width, height]: [f32; 4], fill: Hsla, radius: Pixels) -> Div {
    div()
        .absolute()
        .left(relative(left))
        .top(relative(top))
        .w(relative(width))
        .h(relative(height))
        .rounded(radius)
        .bg(fill)
}

/// A line of text or a level in the bar, `width` of its slot across and `thickness` tall.
fn stroke(width: f32, thickness: Pixels, fill: Hsla, radius: Pixels) -> Div {
    div()
        .w(relative(width))
        .h(thickness)
        .rounded(radius)
        .bg(fill)
}

/// Three muted marks that suggest the playback buttons without drawing the live icons. `round`
/// draws them as the round bars do: circles, the middle one bigger in the cover's colour.
fn transport(height: Pixels, round: bool, cx: &App) -> Div {
    let theme = cx.theme();
    let mark = height * 0.07;
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(mark * 0.8)
        .children((0..3).map(|index| {
            let play = round && index == 1;
            div()
                .size(match play {
                    true => mark * 1.3,
                    false => mark,
                })
                .map(|this| match round {
                    true => this.rounded_full(),
                    false => this.rounded(theme.radius * 0.15),
                })
                .bg(match play {
                    true => theme.primary.opacity(0.6),
                    false => theme.muted_foreground.opacity(0.45),
                })
        }))
}

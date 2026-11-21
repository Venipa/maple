use gpui::prelude::*;
use gpui::{Context, Entity, Pixels, Render, Window, div, px};
use ui::{ActiveTheme as _, VeilEdge, effects, veil};

use super::{Layout, SettingsView};
use crate::screens::equalizer::EqualizerView;

/// How far the rows are blurred where they pass under the header. One blur pass serves every
/// strip, so this is also the widest the haze gets.
const BLUR: Pixels = px(1.);

/// The strip of space and haze that floats over the top of every settings page in the
/// workspace. The workspace lays it over the content outside the page's transition, so a page
/// change fades the rows and nothing else. It measures itself so the pages start below it.
pub struct SettingsHeader {
    view: Entity<SettingsView>,
    /// The equalizer page, which starts below the header too and has to hear when it moves.
    equalizer: Entity<EqualizerView>,
}

impl SettingsHeader {
    pub fn new(
        view: Entity<SettingsView>,
        equalizer: Entity<EqualizerView>,
        _cx: &mut Context<Self>,
    ) -> Self {
        Self { view, equalizer }
    }
}

impl Render for SettingsHeader {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layout = Layout::of(window, cx);
        let theme = *cx.theme();
        let view = self.view.clone();
        let equalizer = self.equalizer.clone();

        div()
            .relative()
            .w_full()
            .flex()
            .justify_center()
            .px(layout.margin)
            // the veil is absolute and takes the header's own size, so the last child, the
            // column, is the one to measure
            .on_children_prepainted(move |bounds, _, cx| {
                let Some(height) = bounds.last().map(|bounds| bounds.size.height) else {
                    return;
                };
                if Layout::set_header(height, cx) {
                    view.update(cx, |_, cx| cx.notify());
                    equalizer.update(cx, |_, cx| cx.notify());
                }
            })
            // A see-through page has content of its own passing under the header and reads
            // worse without the haze, so only the flat fallback is dropped there, since a solid
            // band over a see-through page is a slab.
            .when(effects() || !theme.transparent, |header| {
                header.child(veil(
                    VeilEdge::Top,
                    layout.top,
                    BLUR,
                    theme.background,
                    None,
                    window,
                ))
            })
            .child(div().w_full().h(theme.metrics.inset))
    }
}

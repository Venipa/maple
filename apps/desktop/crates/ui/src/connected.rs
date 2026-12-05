use std::f32::consts::PI;

use gpui::prelude::*;
use gpui::{
    Animation, AnimationExt as _, AnyElement, BoxShadow, Div, ElementId, Interactivity, Pixels,
    SharedString, Stateful, StyleRefinement, Window, div, point, px,
};

use crate::button::Button;
use crate::motion::{mix, paced};
use crate::theme::ActiveTheme as _;

/// The gap between two halves of the pair.
const GAP: Pixels = px(2.);
/// How wide a half is, as a multiple of its height.
const WIDTH: f32 = 1.125;
/// How much of the accent a chosen half takes over the secondary fill, and how much more it
/// takes under the pointer.
const TONE: f32 = 0.28;
const TONE_HOVER: f32 = 0.12;
/// How long the pop of a half turning on lasts, before the listener's pace stretches it.
const POP: std::time::Duration = std::time::Duration::from_millis(180);
/// How far the pop grows a half at its peak.
const POP_SCALE: f32 = 1.15;
/// How far the ring of the pop spreads, and how opaque it starts.
const RING: Pixels = px(6.);
const RING_ALPHA: f32 = 0.35;

/// One half of a pair: its button and whether it is the chosen one.
struct Half {
    button: Button,
    on: bool,
}

/// What a half remembers between frames, to pop when it turns on.
struct Popped {
    on: bool,
    turns: usize,
}

/// A connected button pair, such as thumbs-down and thumbs-up. The halves sit a hair apart,
/// round on the outer ends and small on the inner corners, filled with the secondary colour.
/// The chosen half takes a tint of the accent and pops when it turns on. A lone half is
/// round all the way.
#[derive(IntoElement)]
pub struct Connected {
    id: ElementId,
    base: Stateful<Div>,
    name: Option<SharedString>,
    halves: Vec<Half>,
}

impl Connected {
    #[track_caller]
    pub fn new(id: impl Into<ElementId>) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            id,
            name: None,
            halves: Vec::new(),
        }
    }

    /// What a screen reader calls the group, already resolved from Fluent.
    pub fn name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Adds a half after the ones before it. `on` marks it chosen: it takes the tint and
    /// announces as toggled on. Its icon, tooltip and click stay the caller's.
    pub fn half(mut self, button: Button, on: bool) -> Self {
        self.halves.push(Half { button, on });
        self
    }
}

impl Styled for Connected {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for Connected {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for Connected {
    fn render(self, window: &mut Window, cx: &mut gpui::App) -> impl IntoElement {
        let Self {
            id,
            mut base,
            name,
            halves,
        } = self;
        let theme = *cx.theme();
        let overrides = std::mem::take(base.style());
        let height = theme.metrics.control;
        let outer = height / 2.;
        let inner = theme.radius.min(outer);
        let last = halves.len().saturating_sub(1);
        let tone = mix(theme.secondary, theme.primary, TONE);
        let tone_hover = mix(theme.secondary, theme.primary, TONE + TONE_HOVER);

        let halves = halves.into_iter().enumerate().map(|(at, half)| {
            let Half { button, on } = half;
            let (left, right) = (
                match at {
                    0 => outer,
                    _ => inner,
                },
                match at == last {
                    true => outer,
                    false => inner,
                },
            );
            let button = button
                .fill(
                    match on {
                        true => tone,
                        false => theme.secondary,
                    },
                    match on {
                        true => tone_hover,
                        false => theme.secondary_hover,
                    },
                )
                .tint(match on {
                    true => theme.primary,
                    false => theme.muted_foreground,
                })
                .toggled(on)
                .h(height)
                .w(height * WIDTH)
                .rounded_l(left)
                .rounded_r(right);

            let key =
                ElementId::NamedChild(std::sync::Arc::new(id.clone()), format!("pop-{at}").into());
            let popped = window.use_keyed_state(key.clone(), cx, |_, _| Popped { on, turns: 0 });
            let turns = popped.update(cx, |popped, _| {
                if on && !popped.on {
                    popped.turns += 1;
                }
                popped.on = on;
                popped.turns
            });
            let wrapper = div()
                .flex_none()
                .rounded_l(left)
                .rounded_r(right)
                .child(button);
            match on && turns > 0 {
                true => wrapper
                    .with_animation(
                        ElementId::NamedChild(std::sync::Arc::new(key), turns.to_string().into()),
                        Animation::new(paced(POP)),
                        move |wrapper, t| {
                            let swell = (t * PI).sin();
                            wrapper
                                .layer_scale(1. + (POP_SCALE - 1.) * swell)
                                .shadow(vec![BoxShadow {
                                    color: theme.primary.opacity(RING_ALPHA * (1. - t)),
                                    offset: point(px(0.), px(0.)),
                                    blur_radius: px(0.),
                                    spread_radius: RING * t,
                                    inset: false,
                                }])
                        },
                    )
                    .into_any_element(),
                false => wrapper.into_any_element(),
            }
        });

        let mut group = base
            .role(gpui::accesskit::Role::Group)
            .when_some(name, |this, name| this.aria_label(name))
            .flex()
            .flex_none()
            .items_center()
            .gap(GAP)
            .children(halves.collect::<Vec<AnyElement>>());
        group.style().refine(&overrides);
        group
    }
}

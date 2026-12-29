use std::cell::RefCell;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    App, DevicePixels, Div, Hsla, ImageCacheError, Pixels, RenderImage, SvgSize, Transformation,
    Window, div, px, radians, relative, rgb, size, svg, transparent_black,
};

use crate::button::Button;
use crate::theme::Theme;

/// The five-lobed leaf the onboarding and the setup scatter, an icon of the common pack.
const LEAF: &str = "icons/maple-leaf.svg";
/// Where each glow over the backdrop centres, as parts of the window.
const GLOWS: [(f32, f32); 2] = [(0.18, 0.2), (0.85, 0.85)];
/// A glow is a stack of this many discs, since a fill cannot fade radially.
const GLOW_RINGS: usize = 14;
/// How much stronger each disc paints than its share, so the stack still reads on cream.
const GLOW_BOOST: f32 = 0.6;
/// How far a disabled main button fades.
const FADED: f32 = 0.55;

/// The colours of Maple's onboarding and setup: a warm cream surface with coral and maple red.
/// They do not follow the app theme's own tokens, because these pages have a look of their own,
/// so they live as one named set they read. A set is a plain value: `Brand::of` picks the one for
/// the active theme's appearance, from `light` or `dark`.
#[derive(Clone, Copy)]
pub struct Brand {
    /// The top and the bottom of the backdrop.
    pub cream_top: Hsla,
    pub cream_bottom: Hsla,
    /// The two glows laid over the backdrop, their alpha being how strong they are at the centre.
    pub glow: [Hsla; 2],
    /// The main button, the progress bar, the ticked box and the leaves.
    pub coral: Hsla,
    /// The main button under the pointer.
    pub coral_hover: Hsla,
    /// The maple red of the second glow, the card's rim and the Premium ticks.
    pub red: Hsla,
    /// A step dot that is still to come.
    pub dot_off: Hsla,
    /// Titles.
    pub title: Hsla,
    /// The text of an outline button and of a row.
    pub outline_text: Hsla,
    /// The line under a title, and a row's detail.
    pub detail: Hsla,
    /// The "Step N of 3" label.
    pub step_label: Hsla,
    /// The text of a quiet link button.
    pub link: Hsla,
    /// The border of an outline button and of a row.
    pub outline: Hsla,
    /// The rule beside "or", and the "or" between the rules.
    pub divider: Hsla,
    pub muted: Hsla,
    /// The frosted card's fill and border.
    pub card: Hsla,
    pub card_border: Hsla,
    /// The shadow under the card, its alpha being its strength.
    pub card_shadow: Hsla,
    /// A row's translucent fill, and the fill it lifts to under the pointer.
    pub row: Hsla,
    pub row_hover: Hsla,
    /// The text and the tick on coral.
    pub on_accent: Hsla,
}

impl Brand {
    /// The bare mark, the line-drawn cat on a transparent ground, as the binary's asset source
    /// serves it.
    pub const MARK: &str = "brand/maple-mark.svg";

    /// The set for `theme`'s appearance.
    pub fn of(theme: &Theme) -> Self {
        match theme.background.l < 0.5 {
            true => Self::dark(),
            false => Self::light(),
        }
    }

    /// Cream, plum-brown and coral.
    pub fn light() -> Self {
        let red = hex(0xe2483f);
        let white = Hsla::white();
        Self {
            cream_top: hex(0xfff8f2),
            cream_bottom: hex(0xffeadc),
            glow: [hex(0xffb38a).opacity(0.45), hex(0xff8a65).opacity(0.25)],
            coral: hex(0xff8a65),
            coral_hover: hex(0xff9d7d),
            red,
            dot_off: hex(0xf1d9cc),
            title: hex(0x2b1b1d),
            outline_text: hex(0x5a2d26),
            detail: hex(0x8a6a62),
            step_label: hex(0xa3786a),
            link: hex(0xb0453a),
            outline: hex(0xf0c9b8),
            divider: hex(0xf0d6ca),
            muted: hex(0xb08a7e),
            card: white.opacity(0.72),
            card_border: red.opacity(0.12),
            card_shadow: hex(0xa04628).opacity(0.15),
            row: white.opacity(0.6),
            row_hover: white.opacity(0.9),
            on_accent: hex(0x2b1b1d),
        }
    }

    /// Ember plum: a deep plum-brown ground with a faint coral glow, a warm dark frosted card and
    /// cream text. The coral and the leaves stay as they are in light.
    pub fn dark() -> Self {
        let coral = hex(0xff8a65);
        let white = Hsla::white();
        let black = Hsla::black();
        Self {
            cream_top: hex(0x221719),
            cream_bottom: hex(0x140d0f),
            glow: [coral.opacity(0.22), hex(0xe2483f).opacity(0.16)],
            coral,
            coral_hover: hex(0xff9d7d),
            red: hex(0xe2483f),
            dot_off: hex(0x3a2c2c),
            title: hex(0xfbefe9),
            outline_text: hex(0xf5e9e4),
            detail: hex(0xb9a19a),
            step_label: hex(0xa08a83),
            link: hex(0xffb39a),
            outline: coral.opacity(0.28),
            divider: white.opacity(0.1),
            muted: hex(0x8a7a75),
            card: hex(0x1e1618).opacity(0.72),
            card_border: coral.opacity(0.16),
            card_shadow: black.opacity(0.5),
            row: white.opacity(0.03),
            row_hover: white.opacity(0.08),
            on_accent: hex(0x221719),
        }
    }

    /// Dresses `button` as the main one: dark text on flat coral. The coral is a wrapper's, since a
    /// disabled button fills itself with the theme's grey, so the wrapper fades instead. `radius`
    /// is the button's own. The caller still disables the button itself.
    pub fn primary(&self, button: Button, disabled: bool, radius: Pixels) -> Div {
        let hover = self.coral_hover;
        div()
            .flex()
            .rounded(radius)
            .bg(self.coral)
            .map(|this| match disabled {
                true => this.opacity(FADED),
                false => this.hover(move |style| style.bg(hover)),
            })
            .child(button.backgroundless().tint(self.on_accent))
    }

    /// Gives an outline button the warm border, translucent fill and plum or cream text.
    pub fn outlined(&self, button: Button) -> Button {
        button
            .fill(self.row, self.row_hover)
            .tint(self.outline_text)
            .border_color(self.outline)
    }

    /// Gives a ghost button the quiet link look: coral text and a faint warm hover.
    pub fn quiet(&self, button: Button) -> Button {
        button
            .fill(transparent_black(), self.outline.opacity(0.4))
            .tint(self.link)
    }

    /// The two glows over the backdrop, each reaching `reach` pixels from its centre.
    pub fn glows(&self, reach: f32) -> [impl IntoElement; 2] {
        std::array::from_fn(|at| {
            let ((x, y), color) = (GLOWS[at], self.glow[at]);
            div()
                .absolute()
                .left(relative(x))
                .top(relative(y))
                .children((0..GLOW_RINGS).map(move |ring| {
                    let across = reach * (1. - ring as f32 / GLOW_RINGS as f32);
                    div()
                        .absolute()
                        .left(px(-across))
                        .top(px(-across))
                        .size(px(across * 2.))
                        .rounded_full()
                        .bg(color.alpha(color.a / GLOW_RINGS as f32 * GLOW_BOOST))
                }))
        })
    }

    /// A leaf in coral at `opacity`, `side` pixels wide and tilted by `tilt` degrees.
    pub fn leaf(&self, side: f32, tilt: f32, opacity: f32) -> gpui::Svg {
        svg()
            .path(icons::path(LEAF))
            .size(px(side))
            .flex_none()
            .text_color(self.coral.opacity(opacity))
            .with_transformation(Transformation::rotate(radians(tilt.to_radians())))
    }

    /// The mark rasterized at the size it is drawn, for an `img`. `img` renders an SVG at twice
    /// its intrinsic 160 px and the GPU shrinks that without mipmaps, so a small mark goes jagged.
    pub fn sharp_mark(
        drawn: Pixels,
    ) -> impl Fn(&mut Window, &mut App) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        thread_local! {
            static MARK: RefCell<Option<(i32, Arc<RenderImage>)>> = const { RefCell::new(None) };
        }
        move |window, cx| {
            let side = (f32::from(drawn) * window.scale_factor()).round() as i32;
            if let Some(image) = MARK.with_borrow(|mark| {
                mark.as_ref()
                    .filter(|(at, _)| *at == side)
                    .map(|(_, image)| image.clone())
            }) {
                return Some(Ok(image));
            }
            let rendered = (|| {
                let bytes = cx
                    .asset_source()
                    .load(Self::MARK)?
                    .ok_or_else(|| ImageCacheError::Asset(Self::MARK.into()))?;
                let renderer = cx.svg_renderer();
                let svg = renderer.parse_svg(&bytes)?;
                let exact = SvgSize::ExactSize(size(DevicePixels(side), DevicePixels(side)));
                Ok(renderer.render_parsed(&svg, exact)?)
            })();
            if let Ok(image) = &rendered
                && let Some((_, old)) = MARK.replace(Some((side, image.clone())))
            {
                window.drop_image(old).ok();
            }
            Some(rendered)
        }
    }
}

fn hex(value: u32) -> Hsla {
    rgb(value).into()
}

//! The faces of the people in a Maple Session, and how a person is named and drawn.

use gpui::prelude::*;
use std::hash::{DefaultHasher, Hash, Hasher};

use gpui::{
    AnyElement, Div, ElementId, FontWeight, Hsla, Pixels, SharedString, Window, div, px, rgb, svg,
};
use i18n::t;
use ui::{Avatar, Text, Theme, snapped};

/// One person in a Maple Session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Member {
    /// What the session goes by to name the person, as removing them does.
    pub id: String,
    pub name: String,
    /// The address of their picture, when they have one.
    pub image: Option<String>,
    /// Whether they own the session.
    pub host: bool,
    /// Whether they are the listener.
    pub you: bool,
}

/// How much of a face the next one covers while the faces rest, and the gap between them once
/// they spread apart, both as parts of a face's width.
const FACE_OVERLAP: f32 = 0.5;
const FACE_GAP: f32 = 0.15;
/// The ring round each face that parts it from the one it covers.
const RING: Pixels = px(1.);
/// The colours a person without a picture is drawn in, picked by their id. A person keeps their colour whatever the theme is, so these are literals and never theme
/// tokens.
const FACE_COLORS: [u32; 8] = [
    0x509bf5, 0xaf2896, 0xe8115b, 0xff6437, 0xf59b23, 0x27856a, 0x8d67ab, 0x1e90a0,
];
/// How much of a placeholder the person glyph fills, and how far darker than the colour it is.
const GLYPH: f32 = 0.6;
const GLYPH_SHADE: f32 = 0.45;
/// How tall a placeholder's initial stands, as a part of the face, and its colour, white on
/// every face colour whatever the theme is, so a literal like `FACE_COLORS`.
const INITIAL: f32 = 0.45;
const INITIAL_COLOR: u32 = 0xffffff;

/// What to call `member`: their name, or the id the provider knows them by when it gave none.
pub(crate) fn name(member: &Member) -> &str {
    match member.name.is_empty() {
        true => &member.id,
        false => &member.name,
    }
}

/// A member's round picture at `size`, or while they have none the first letter of their name
/// on the colour their id picks, so two people without pictures still tell apart. A name with no
/// letter to show gets a person glyph instead.
pub(crate) fn face(member: &Member, size: Pixels) -> AnyElement {
    if let Some(image) = &member.image {
        return Avatar::new(Some(image.clone()))
            .size(size)
            .into_any_element();
    }
    let color = color_of(&member.id);
    let glyph = Hsla {
        l: color.l * GLYPH_SHADE,
        ..color
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded_full()
        .bg(color)
        .map(|this| match initial(name(member)) {
            Some(letter) => this
                .text_size(size * INITIAL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(INITIAL_COLOR))
                .child(letter),
            None => this.child(
                svg()
                    .path(icons::path("icons/user.svg"))
                    .size(size * GLYPH)
                    .text_color(glyph),
            ),
        })
        .into_any_element()
}

/// The capital of the first letter or digit in `name`, if it has one.
fn initial(name: &str) -> Option<SharedString> {
    let first = name.chars().find(|c| c.is_alphanumeric())?;
    Some(first.to_uppercase().collect::<String>().into())
}

/// The placeholder colour for the person `id` names, the same one on every launch.
fn color_of(id: &str) -> Hsla {
    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    let at = (hasher.finish() % FACE_COLORS.len() as u64) as usize;
    rgb(FACE_COLORS[at]).into()
}

/// The first `limit` members' faces in a row at `size`, with how many more there are after them.
/// At `spread` 0 each face half covers the one before it, and at 1 they stand apart. The faces are
/// placed by hand inside a box as wide as they reach, since flex layout does not count a negative
/// margin into its width and would let the next element cover them. They stand from the box's
/// left edge, which stays put while they spread, and step by one snapped distance, so no face
/// rounds to a different pixel than its neighbours from frame to frame.
pub(crate) fn faces(
    members: &[Member],
    limit: usize,
    size: Pixels,
    spread: f32,
    window: &Window,
    theme: &Theme,
) -> Div {
    let shown = members.len().min(limit);
    let more = members.len().saturating_sub(limit);
    // every length is a whole number of device pixels, so the layout rounds nothing unevenly
    let size = snapped(size, window);
    let ring = snapped(RING, window);
    let outer = size + ring * 2.;
    let pitch = snapped(
        outer + size * (FACE_GAP * spread - FACE_OVERLAP * (1. - spread)),
        window,
    );
    let last = shown.saturating_sub(1);
    let width = outer + pitch * last as f32;
    // a ring in the strip's colour keeps a face apart from the one it covers, and fades once
    // they spread and no longer overlap
    let ringed = |at: usize, face: AnyElement| {
        div()
            .absolute()
            .top_0()
            .left(pitch * at as f32)
            .size(outer)
            .rounded_full()
            .border(ring)
            .border_color(theme.popover.opacity(1. - spread))
            .child(face)
    };

    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(size * FACE_GAP)
        .child(
            div().relative().flex_none().w(width).h(outer).children(
                members
                    .iter()
                    .take(limit)
                    .enumerate()
                    .map(|(at, member)| ringed(at, face(member, size))),
            ),
        )
        .when(more > 0, |this| {
            this.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(size)
                    .min_w(size)
                    .px_1()
                    .rounded_full()
                    .bg(theme.secondary)
                    .text_size(theme.text(Text::Tiny))
                    .text_color(theme.muted_foreground)
                    .child(t!("common-more-count", count = more)),
            )
        })
}

/// A small tag beside a member's name, which screen readers reach under `id`.
pub(crate) fn badge(
    id: impl Into<ElementId>,
    label: SharedString,
    theme: &Theme,
) -> impl IntoElement {
    ui::spoken(id, label)
        .flex_none()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(theme.muted)
        .text_size(theme.text(Text::Tiny))
        .text_color(theme.muted_foreground)
}

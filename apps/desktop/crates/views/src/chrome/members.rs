//! The Members panel of the right sidebar: who is in the Maple Session the listener is in, with
//! the session's code and the way out of it. `state::Listening` answers everything, and this only
//! draws it.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{Context, Entity, Render, SharedString, Window, div};
use i18n::t;
use state::{Listening, Maple};
use ui::{ActiveTheme as _, Button, Glowing as _, Text, eyebrow, snapped, vacant};

use crate::chrome::jam::{self, Member};
use crate::chrome::session;

/// How many faces the summary shows before it counts the rest.
const FACES: usize = 6;

/// The session the panel lists.
struct Session {
    code: String,
    hosting: bool,
    reconnecting: bool,
}

pub(crate) struct Members {
    listening: Entity<Listening>,
}

impl Members {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let listening = Maple::global(cx).listening.clone();
        cx.observe(&listening, |_, _, cx| cx.notify()).detach();
        Self { listening }
    }

    /// The session the listener is in and the people in it, the host first.
    fn gathering(&self, cx: &gpui::App) -> Option<(Session, Vec<Member>)> {
        let listening = self.listening.read(cx);
        let room = listening.room()?;
        Some((
            Session {
                code: room.code.clone(),
                hosting: room.hosting(),
                reconnecting: listening.reconnecting(),
            },
            session::people(room),
        ))
    }

    /// The buttons under the faces: the session's code to copy and the way out.
    fn actions(&self, gathering: Session) -> Vec<Button> {
        let Session { code, hosting, .. } = gathering;
        let listening = self.listening.clone();
        vec![
            Button::new("members-code")
                .ghost()
                .small()
                .icon("icons/copy.svg")
                // the code itself stays off screen, where anyone looking could read it
                .label(t!("devices-session-copy"))
                .on_click(move |_, _, cx| session::copy_code(&code, cx)),
            Button::new("members-leave")
                .ghost()
                .small()
                .icon("icons/log-out.svg")
                .label(match hosting {
                    true => t!("devices-session-end"),
                    false => t!("devices-session-leave"),
                })
                .on_click(move |_, _, cx| {
                    listening.update(cx, |listening, cx| listening.leave(cx))
                }),
        ]
    }
}

impl Render for Members {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .h(snapped(theme.metrics.header, window))
            .px_2()
            .border_b_1()
            .border_color(theme.border)
            .child(eyebrow(t!("members-title"), cx));
        let root = div()
            .id("members")
            .role(Role::Complementary)
            .aria_label(t!("members-title"))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(header);

        let Some((gathering, people)) = self.gathering(cx) else {
            return root.child(
                vacant(t!("members-empty"), cx)
                    .id("members-empty")
                    .role(Role::Label)
                    .aria_value(t!("members-empty"))
                    .flex_1(),
            );
        };

        let count = people.len();
        let status = match gathering.reconnecting {
            true => t!("devices-session-reconnecting"),
            false => t!("devices-session-people", count = count),
        };
        // whoever started the session may send anyone else out of it
        let removable = gathering.hosting;
        let actions = self.actions(gathering);

        let listening = self.listening.clone();
        let rows = people.iter().enumerate().map(|(index, member)| {
            let id = member.id.clone();
            // the listener reads as "You"
            let shown: SharedString = match member.you {
                true => t!("devices-jam-you"),
                false => SharedString::from(jam::name(member).to_owned()),
            };
            let listening = listening.clone();
            div()
                .id(SharedString::from(format!("member-{}", member.id)))
                .role(Role::ListItem)
                .aria_label(shown.clone())
                .aria_position_in_set(index + 1)
                .aria_size_of_set(count)
                .flex()
                .items_center()
                .gap_2()
                .h(theme.metrics.row)
                .px_2()
                .rounded(theme.radius)
                .child(jam::face(member, theme.metrics.control_small))
                .child(div().flex_1().min_w_0().truncate().child(shown))
                .when(member.host, |this| {
                    this.child(jam::badge(
                        ("member-host", index),
                        t!("devices-jam-host"),
                        &theme,
                    ))
                })
                .when(removable && !member.host && !member.you, |this| {
                    this.child(
                        Button::new(("member-remove", index))
                            .small()
                            .name(t!("devices-jam-remove-member", name = jam::name(member)))
                            .label(t!("devices-jam-remove"))
                            .on_click(move |_, _, cx| listening.read(cx).kick(&id)),
                    )
                })
                .glowed(theme.secondary_hover)
        });

        root.child(
            div()
                .flex()
                .flex_col()
                .flex_none()
                .items_center()
                .gap_2()
                .p_3()
                .border_b_1()
                .border_color(theme.border)
                .child(
                    div()
                        .id("members-faces")
                        .role(Role::Label)
                        .aria_value(status.clone())
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .max_w_full()
                        .child(jam::faces(
                            &people,
                            FACES,
                            theme.metrics.control,
                            0.,
                            window,
                            &theme,
                        ))
                        .child(
                            div()
                                .max_w_full()
                                .truncate()
                                .text_size(theme.text(Text::Small))
                                .text_color(theme.muted_foreground)
                                .child(status),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .justify_center()
                        .gap_1()
                        .children(actions),
                ),
        )
        .child(
            div()
                .id("members-list")
                .role(Role::List)
                .aria_label(t!("members-title"))
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p_2()
                .children(rows),
        )
    }
}

/// The people in the Maple Session the listener is in, the host first, or none.
pub(crate) fn gathered(cx: &gpui::App) -> Vec<Member> {
    Maple::global(cx)
        .listening
        .read(cx)
        .room()
        .map(session::people)
        .unwrap_or_default()
}

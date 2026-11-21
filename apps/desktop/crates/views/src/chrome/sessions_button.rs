use gpui::prelude::*;
use gpui::{App, Context, Entity, Window, div};
use i18n::t;
use input::ShowMembers;
use state::{Listening, Maple};
use ui::{ActiveTheme as _, MenuItem, Picker, Popovers};

use crate::chrome::jam;
use crate::chrome::members::gathered;

/// The key of the button's popover among the popovers it belongs to.
const KEY: &str = "sessions";
/// How many faces the Members item shows, and how much of a small control each one fills.
const MEMBER_FACES: usize = 3;
const MEMBER_FACE: f32 = 0.7;

/// The player bar's Sessions button, for listening together: Maple Sessions. It draws nothing
/// while Sessions are unavailable.
pub(crate) struct SessionsButton {
    listening: Entity<Listening>,
    popovers: Popovers,
}

impl SessionsButton {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let listening = Maple::global(cx).listening.clone();
        cx.observe(&listening, |_, _, cx| cx.notify()).detach();

        Self {
            listening,
            popovers: Popovers::default(),
        }
    }

    /// Opens the Members panel, with the first faces of the people in the session at the end of
    /// the row. `None` while the listener is not in one.
    fn members_item(&self, window: &Window, cx: &App) -> Option<MenuItem> {
        let people = gathered(cx);
        if people.is_empty() {
            return None;
        }
        let theme = *cx.theme();
        let faces = jam::faces(
            &people,
            MEMBER_FACES,
            theme.metrics.control_small * MEMBER_FACE,
            0.,
            window,
            &theme,
        );
        Some(
            MenuItem::new("members", t!("members-title"))
                .icon("icons/user.svg")
                .trailing(faces)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ShowMembers), cx)),
        )
    }

    /// Starting or joining a Maple Session, or what to do with the one the listener is in.
    fn session_items(&self, cx: &App) -> Vec<MenuItem> {
        let listening = self.listening.clone();
        let state = listening.read(cx);
        let Some(room) = state.room() else {
            return vec![
                MenuItem::new("session-start", t!("devices-session-start"))
                    .icon("icons/users-round-collaboration.svg")
                    .when(state.asking(), MenuItem::disabled)
                    .on_click({
                        let listening = listening.clone();
                        move |_, _, cx| listening.update(cx, |listening, cx| listening.start(cx))
                    }),
                MenuItem::new("session-join", t!("devices-session-join"))
                    .icon("icons/rectangle-ellipsis.svg")
                    .when(state.asking(), MenuItem::disabled)
                    .on_click(move |_, _, cx| {
                        listening.update(cx, |listening, cx| listening.show_join(true, cx))
                    }),
            ];
        };
        vec![
            MenuItem::new("session-code", t!("devices-session-code-menu"))
                .icon("icons/rectangle-ellipsis.svg")
                .on_click({
                    let listening = listening.clone();
                    move |_, _, cx| {
                        listening.update(cx, |listening, cx| listening.show_code(true, cx))
                    }
                }),
            MenuItem::new(
                "session-leave",
                match room.hosting() {
                    true => t!("devices-session-end"),
                    false => t!("devices-session-leave"),
                },
            )
            .icon("icons/log-out.svg")
            .on_click(move |_, _, cx| listening.update(cx, |listening, cx| listening.leave(cx))),
        ]
    }
}

impl Render for SessionsButton {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let listening = self.listening.read(cx);
        if !listening.available(cx) {
            return div().into_any_element();
        }

        let theme = *cx.theme();
        let together = listening.room().is_some();
        let mut items = Vec::new();
        items.extend(self.members_item(window, cx));
        items.extend(self.session_items(cx));
        // an accent dot over the icon says a session is under way
        let busy = together;

        Picker::icon(KEY, &self.popovers, "icons/monitor-speaker.svg")
            .tooltip_above("player-sessions")
            .tint(match busy {
                true => theme.foreground,
                false => theme.muted_foreground,
            })
            .when(busy, |picker| picker.status(theme.primary))
            .width(Picker::WIDE)
            .items(items)
            .into_any_element()
    }
}

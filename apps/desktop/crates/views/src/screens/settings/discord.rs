use gpui::prelude::*;
use gpui::{AnyElement, App, Context};
use i18n::t;
use state::DiscordName;
use ui::{Button, MenuItem, Picker, TabBar};

use super::{Group, SettingsView, Slot};

const DISCORD_NAME: &str = "discord-name";
const DISCORD_PAUSE_TIMEOUT: &str = "discord-pause-timeout";
/// The pause timeouts on offer, in seconds, 0 for never.
const PAUSE_TIMEOUTS: [u32; 8] = [0, 30, 60, 120, 300, 600, 900, 1800];

impl SettingsView {
    /// The Discord page. While the status is off only the master switch and the local files
    /// row stand, since the rest shapes a status nobody sees.
    pub(super) fn discord_groups(&self, cx: &App) -> Vec<Group> {
        let settings = self.settings.read(cx);
        let mut groups = vec![Group::untitled().rows([Slot::Discord])];
        if settings.discord_presence() {
            // The timeout only counts while paused statuses are shown.
            let timeout = settings
                .discord_show_paused()
                .then_some(Slot::DiscordPauseTimeout);
            groups.push(
                Group::new("settings-group-status", "icons/radio.svg").rows(
                    [Slot::DiscordName, Slot::DiscordShowPaused]
                        .into_iter()
                        .chain(timeout)
                        .chain([
                            Slot::DiscordBadge,
                            Slot::DiscordUploadCovers,
                            Slot::DiscordAnonymous,
                        ]),
                ),
            );
            groups.push(
                Group::new("settings-discord-buttons", "icons/link.svg")
                    .rows([Slot::DiscordButtons]),
            );
        }
        groups.push(
            Group::new("settings-group-local-files", "icons/file-music.svg")
                .rows([Slot::ArtworkForLocal]),
        );
        groups
    }

    pub(super) fn discord_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).discord_presence();

        super::rows::switch_row("discord", t!("settings-discord"), on, cx)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_discord_presence(!on, cx));
            }))
            .into_any_element()
    }

    pub(super) fn discord_name_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.settings.read(cx).discord_name();

        let picker = Picker::new(
            DISCORD_NAME,
            &self.popovers,
            i18n::lookup(chosen.key(), None),
        )
        .width(Picker::NARROW)
        .items(DiscordName::ALL.map(|name| {
            MenuItem::new(name.id(), i18n::lookup(name.key(), None))
                .selected(name == chosen)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings
                        .update(cx, |settings, cx| settings.set_discord_name(name, cx));
                    cx.notify();
                }))
        }));

        self.row(
            t!("settings-discord-name"),
            picker.name(t!("settings-discord-name")).into_any_element(),
        )
    }

    pub(super) fn discord_show_paused_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).discord_show_paused();

        super::rows::switch_row(
            "discord-show-paused",
            t!("settings-discord-show-paused"),
            on,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings
                .update(cx, |settings, cx| settings.set_discord_show_paused(!on, cx));
        }))
        .into_any_element()
    }

    pub(super) fn discord_pause_timeout_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self
            .settings
            .read(cx)
            .discord_pause_timeout()
            .map_or(0, |timeout| timeout.as_secs() as u32);

        let picker = Picker::new(DISCORD_PAUSE_TIMEOUT, &self.popovers, timeout_label(chosen))
            .width(Picker::NARROW)
            .items(PAUSE_TIMEOUTS.map(|seconds| {
                MenuItem::new(
                    ("discord-pause-timeout", seconds as usize),
                    timeout_label(seconds),
                )
                .selected(seconds == chosen)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings.update(cx, |settings, cx| {
                        settings.set_discord_pause_timeout(seconds, cx)
                    });
                    cx.notify();
                }))
            }));

        self.row(
            t!("settings-discord-pause-timeout"),
            picker
                .name(t!("settings-discord-pause-timeout"))
                .into_any_element(),
        )
    }

    pub(super) fn discord_badge_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).discord_badge();

        super::rows::switch_row("discord-badge", t!("settings-discord-badge"), on, cx)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_discord_badge(!on, cx));
            }))
            .into_any_element()
    }

    pub(super) fn artwork_for_local_files_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).artwork_for_local_files();

        super::rows::switch_row(
            "artwork-for-local-files",
            t!("settings-artwork-for-local-files"),
            on,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings.update(cx, |settings, cx| {
                settings.set_artwork_for_local_files(!on, cx)
            });
        }))
        .into_any_element()
    }

    pub(super) fn discord_upload_covers_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).discord_upload_covers();

        super::rows::switch_row(
            "discord-upload-covers",
            t!("settings-discord-upload-covers"),
            on,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings.update(cx, |settings, cx| {
                settings.set_discord_upload_covers(!on, cx)
            });
        }))
        .into_any_element()
    }

    pub(super) fn discord_anonymous_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).discord_without_details();

        super::rows::switch_row(
            "discord-anonymous",
            t!("settings-discord-anonymous"),
            on,
            cx,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.settings.update(cx, |settings, cx| {
                settings.set_discord_without_details(!on, cx)
            });
        }))
        .into_any_element()
    }

    /// The buttons under the status, each a segment that turns on and off by itself.
    pub(super) fn discord_buttons_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.settings.read(cx);
        let maple = settings.discord_maple_button();
        let provider = settings.discord_provider_button();

        let buttons = TabBar::new("discord-buttons")
            .name(t!("settings-discord-buttons"))
            .flex_none()
            .items([
                Button::new("discord-button-provider")
                    .label(t!("settings-discord-name-provider"))
                    .small()
                    .ghost()
                    .selected(provider)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.update(cx, |settings, cx| {
                            settings.set_discord_provider_button(!provider, cx)
                        });
                        cx.notify();
                    })),
                Button::new("discord-button-maple")
                    .label(t!("common-maple"))
                    .small()
                    .ghost()
                    .selected(maple)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.update(cx, |settings, cx| {
                            settings.set_discord_maple_button(!maple, cx)
                        });
                        cx.notify();
                    })),
            ]);

        self.row(t!("settings-discord-buttons"), buttons.into_any_element())
    }
}

/// How a pause timeout of `seconds` reads, in whole minutes from a minute up.
fn timeout_label(seconds: u32) -> gpui::SharedString {
    match seconds {
        0 => t!("settings-discord-pause-never"),
        seconds if seconds % 60 == 0 => {
            t!("settings-discord-pause-minutes", count = seconds / 60)
        }
        seconds => t!("settings-discord-pause-seconds", count = seconds),
    }
}

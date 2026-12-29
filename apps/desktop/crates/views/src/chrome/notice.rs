//! The chips in the title bar, left of the account: one for every missing system requirement,
//! then the update on offer. Each chip says where things stand and opens a panel with the one
//! thing to do about it.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{AnyElement, App, ClickEvent, FontWeight, Pixels, SharedString, Window, div, px};
use i18n::t;
use music::SoundServer;
use state::{Maple, Requirement, UpdateState};
use ui::{ActiveTheme as _, Button, Menu, Picker, Popovers, Text, corners};

const ICON: Pixels = px(14.);
/// How wide a chip's panel is.
const PANEL: Pixels = px(320.);
/// Where the README says what to install alongside Maple.
const INSTALL: &str = "https://github.com/Venipa/maple#linux";
/// The page a version that did not start links to.
const RELEASES: &str = "https://github.com/Venipa/maple/releases";

type Handler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// What a chip shows and its panel holds.
struct Chip {
    key: &'static str,
    /// The chip's leading icon, or `None` for the spinner of a download in flight.
    icon: Option<&'static str>,
    label: SharedString,
    title: SharedString,
    detail: Option<SharedString>,
    /// The one filled action, first in the panel's bottom row.
    action: Option<Button>,
    /// Whether the chip reports something that went wrong, in the danger colour.
    alarm: bool,
    /// Puts the notice away: Later for an update, Dismiss for a requirement.
    later: Option<(SharedString, Handler)>,
    /// A quieter last button, such as the release notes or Don't show again.
    extra: Vec<Button>,
}

/// The chips for every notice there is now, in order: missing requirements first, then the
/// update. The title bar that draws them observes the updates and requirements.
pub(crate) fn chips(popovers: &Popovers, cx: &App) -> Vec<AnyElement> {
    Maple::global(cx)
        .requirements
        .read(cx)
        .shown(cx)
        .into_iter()
        .map(|requirement| self::requirement(requirement, popovers))
        .chain(update(popovers, cx))
        .map(|chip| element(chip, popovers, cx))
        .collect()
}

fn requirement(requirement: Requirement, popovers: &Popovers) -> Chip {
    let (key, icon, label, title, detail) = match requirement {
        Requirement::AudioBridge(server) => (
            "requirement-audio-bridge",
            "icons/volume-x.svg",
            t!("requirement-audio-bridge-chip"),
            t!("requirement-audio-bridge-title"),
            t!(
                "requirement-audio-bridge",
                server = match server {
                    SoundServer::PipeWire => "pipewire",
                    SoundServer::PulseAudio => "pulseaudio",
                }
            ),
        ),
        Requirement::AudioOutput => (
            "requirement-audio-output",
            "icons/volume-x.svg",
            t!("requirement-audio-output-title"),
            t!("requirement-audio-output-title"),
            t!("requirement-audio-output"),
        ),
        Requirement::WebEngine => (
            "requirement-web-engine",
            "icons/circle-alert.svg",
            t!("requirement-web-engine-chip"),
            t!("requirement-web-engine-title"),
            t!("requirement-web-engine"),
        ),
    };
    let (close, silence) = (popovers.clone(), popovers.clone());

    Chip {
        key,
        icon: Some(icon),
        label,
        title,
        detail: Some(detail),
        alarm: false,
        action: Some(link(
            SharedString::from(format!("{key}-help")),
            t!("requirement-help"),
            INSTALL.to_owned(),
        )),
        later: Some((
            t!("common-dismiss"),
            Box::new(move |_, _, cx| {
                close.close();
                let requirements = Maple::global(cx).requirements.clone();
                requirements.update(cx, |requirements, cx| requirements.dismiss(requirement, cx));
            }),
        )),
        extra: vec![
            Button::new(SharedString::from(format!("{key}-never")))
                .ghost()
                .small()
                .label(t!("notice-never"))
                .on_click(move |_, _, cx| {
                    silence.close();
                    let requirements = Maple::global(cx).requirements.clone();
                    requirements
                        .update(cx, |requirements, cx| requirements.silence(requirement, cx));
                }),
        ],
    }
}

/// The update's chip: offered, downloading, ready for a restart, failed, or gone back to the
/// version before. A build a package manager keeps up to date offers its release notes instead of
/// installing.
fn update(popovers: &Popovers, cx: &App) -> Option<Chip> {
    let updates = Maple::global(cx).updates.clone();
    let read = updates.read(cx);
    let state = read.state().clone();
    let installable = read.installable();
    let running = state::version();
    let notes = |page: &str| {
        page.starts_with("https://").then(|| {
            link(
                SharedString::from("update-notes"),
                t!("update-notes"),
                page.to_owned(),
            )
        })
    };
    let later = |updates: gpui::Entity<state::Updates>| -> (SharedString, Handler) {
        let popovers = popovers.clone();
        (
            t!("update-later"),
            Box::new(move |_, _, cx| {
                popovers.close();
                updates.update(cx, |updates, cx| updates.dismiss(cx));
            }),
        )
    };

    let chip = |icon, label, title, detail| Chip {
        key: "update",
        icon,
        label,
        title,
        detail,
        action: None,
        alarm: false,
        later: None,
        extra: Vec::new(),
    };
    Some(match state {
        UpdateState::Quiet => return None,
        UpdateState::Offered(release) => {
            let version = release.version.as_str();
            let install = updates.clone();
            let mut chip = chip(
                Some("icons/download.svg"),
                t!("update-now"),
                t!("update-available", version = version),
                Some(t!("update-running", running = running)),
            );
            match installable {
                true => {
                    let popovers = popovers.clone();
                    chip.action = Some(
                        Button::new("update-now")
                            .primary()
                            .small()
                            .icon("icons/download.svg")
                            .label(t!("update-now"))
                            .on_click(move |_, _, cx| {
                                popovers.close();
                                install.update(cx, |updates, cx| updates.install(cx));
                            }),
                    );
                    chip.extra.extend(notes(&release.page));
                }
                false => chip.action = notes(&release.page).map(Button::primary),
            }
            chip.later = Some(later(updates));
            chip
        }
        UpdateState::Fetching { percent } => {
            let label = match percent {
                Some(percent) => t!("update-chip-percent", percent = percent),
                None => t!("update-chip-working"),
            };
            chip(None, label, t!("update-working"), None)
        }
        UpdateState::Ready(release) => {
            let restart = updates.clone();
            let mut chip = chip(
                Some("icons/rotate-cw.svg"),
                t!("update-chip-ready"),
                t!("update-ready", version = release.version.as_str()),
                Some(t!("update-ready-detail", running = running)),
            );
            chip.action = Some(
                Button::new("update-restart")
                    .primary()
                    .small()
                    .label(t!("update-restart"))
                    .on_click(move |_, _, cx| {
                        restart.update(cx, |updates, cx| updates.restart(cx));
                    }),
            );
            chip.later = Some(later(updates));
            chip.extra.extend(notes(&release.page));
            chip
        }
        UpdateState::Failed => {
            let mut chip = chip(
                Some("icons/circle-alert.svg"),
                t!("update-chip-failed"),
                t!("update-chip-failed"),
                Some(t!("update-failed")),
            );
            chip.later = Some(later(updates));
            chip
        }
        UpdateState::WentBack { version } => {
            let version = version.as_str();
            let mut chip = chip(
                Some("icons/circle-alert.svg"),
                t!("update-chip-failed"),
                t!("update-went-back", version = version),
                Some(t!(
                    "update-went-back-detail",
                    running = running,
                    version = version
                )),
            );
            chip.alarm = true;
            let popovers = popovers.clone();
            chip.action = Some(
                Button::new("update-went-back-ok")
                    .primary()
                    .small()
                    .label(t!("common-ok"))
                    .on_click(move |_, _, cx| {
                        popovers.close();
                        updates.update(cx, |updates, cx| updates.dismiss(cx));
                    }),
            );
            chip.extra.push(link(
                SharedString::from("update-releases"),
                t!("update-releases"),
                RELEASES.to_owned(),
            ));
            chip
        }
    })
}

/// Draws one chip and its panel: the title, the detail, then the action, Later and the quieter
/// buttons on one row.
fn element(chip: Chip, popovers: &Popovers, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let Chip {
        key,
        icon,
        label,
        title,
        detail,
        action,
        alarm,
        later,
        extra,
    } = chip;
    let ink = match alarm {
        true => theme.danger_foreground,
        false => theme.foreground,
    };
    let leading = match icon {
        Some(icon) => gpui::svg()
            .path(icons::path(icon))
            .size(ICON)
            .flex_none()
            .text_color(ink)
            .into_any_element(),
        None => ui::Spinner::new(SharedString::from(format!("{key}-spinner"))).into_any_element(),
    };

    let panel = div()
        .id(SharedString::from(format!("{key}-panel")))
        .role(Role::Alert)
        .aria_label(title.clone())
        .when_some(detail.clone(), |this, detail| this.aria_description(detail))
        .flex()
        .flex_col()
        .gap_1()
        .p_1()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
        .children(detail.map(|detail| {
            div()
                .text_size(theme.text(Text::Small))
                .text_color(theme.muted_foreground)
                .child(detail)
        }))
        .when(
            action.is_some() || later.is_some() || !extra.is_empty(),
            |this| {
                this.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_2()
                        .mt_3()
                        .children(action)
                        .children(later.map(|(label, on_click)| {
                            Button::new(SharedString::from(format!("{key}-later")))
                                .ghost()
                                .small()
                                .label(label)
                                .on_click(on_click)
                        }))
                        .child(div().flex_1())
                        .children(extra),
                )
            },
        );
    let menu = Menu::new(SharedString::from(format!("{key}-menu")))
        .name(label.clone())
        .w(PANEL)
        .roomy(theme.metrics.pad, corners(theme.radius))
        .header(panel);

    Picker::plain(key, popovers, label)
        .chip()
        .alarm(alarm)
        .leading(leading)
        .menu(menu)
        .into_any_element()
}

/// A button that opens `url`, with the external-link arrow after its label.
fn link(id: SharedString, label: SharedString, url: String) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .label(label)
        .trailing("icons/external-link.svg")
        .on_click(move |_, _, cx| cx.open_url(&url))
}

use std::cell::RefCell;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, DevicePixels, FontWeight, ImageCacheError, Pixels, RenderImage,
    SharedString, SvgSize, Window, div, img, size,
};
use i18n::t;
use state::Channel;
use ui::{ActiveTheme as _, Text};

use super::rows::{outward, segmented};
use super::{Group, SettingsView, Slot, group_heading};

const LICENSE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";
const SOURCE_URL: &str = "https://github.com/Venipa/maple";
const WEBSITE_URL: &str = "https://maple.youtube-music.app";
const ISSUES_URL: &str = "https://github.com/Venipa/maple/issues";
/// The round badge's size in covers, and the bare mark's share of it.
const BADGE: f32 = 0.7;
const MARK_IN_BADGE: f32 = 0.5;
/// The bare mark, as the binary's asset source serves it.
const BADGE_MARK: &str = "brand/maple-mark.svg";

/// The mark rasterized at the size it is drawn. `img` renders an SVG at twice its intrinsic
/// 160 px and the GPU shrinks that without mipmaps, so at badge size the edges go jagged.
fn sharp_mark(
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
                .load(BADGE_MARK)?
                .ok_or_else(|| ImageCacheError::Asset(BADGE_MARK.into()))?;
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

/// `git shortlog -sne HEAD` as the build script captured it, empty when it could not.
mod built {
    include!(concat!(env!("OUT_DIR"), "/contributors.rs"));
    pub(super) const LOG: &str = SHORTLOG;
}

/// One person from the project's history and how many commits they made.
#[derive(Debug, PartialEq, Eq)]
struct Contributor {
    name: String,
    commits: usize,
    /// The GitHub login, known only when one of their commits used a GitHub noreply address.
    login: Option<String>,
}

impl Contributor {
    /// Up to two capital letters from the first two words of the name, for the avatar circle.
    fn initials(&self) -> String {
        self.name
            .split_whitespace()
            .take(2)
            .filter_map(|word| word.chars().next())
            .flat_map(char::to_uppercase)
            .collect()
    }
}

/// Reads `git shortlog -sne` lines (`  12<tab>Name <mail>`) into contributors, most commits
/// first. Lines of one name under different mail addresses become one person, bots are skipped,
/// and a GitHub noreply address gives the person's login.
fn parse_shortlog(log: &str) -> Vec<Contributor> {
    let mut people: Vec<Contributor> = Vec::new();
    for line in log.lines() {
        let Some((commits, who)) = line.trim().split_once('\t') else {
            continue;
        };
        let Ok(commits) = commits.trim().parse::<usize>() else {
            continue;
        };
        let (name, mail) = who
            .rsplit_once(" <")
            .map_or((who, ""), |(name, mail)| (name, mail.trim_end_matches('>')));
        let name = name.trim();
        if name.is_empty() || name.ends_with("[bot]") {
            continue;
        }
        let login = github_login(mail);
        match people.iter_mut().find(|person| person.name == name) {
            Some(person) => {
                person.commits += commits;
                person.login = person.login.take().or(login);
            }
            None => people.push(Contributor {
                name: name.to_owned(),
                commits,
                login,
            }),
        }
    }
    people.sort_by_key(|person| std::cmp::Reverse(person.commits));
    people
}

impl SettingsView {
    pub(super) fn about_groups(&self) -> Vec<Group> {
        let itself = state::updates_itself()
            .then_some([Slot::AutoUpdate, Slot::Channel])
            .into_iter()
            .flatten();
        vec![
            Group::new("settings-about-updates")
                .rows([Slot::Updates].into_iter().chain(itself).chain([Slot::Log])),
            Group::new("settings-about-links").rows([
                Slot::Source,
                Slot::Website,
                Slot::Issues,
                Slot::License,
            ]),
        ]
    }

    pub(super) fn updates_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).check_updates();

        super::rows::switch_row("check-updates", t!("settings-check-updates"), on, cx)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_check_updates(!on, cx));
            }))
            .into_any_element()
    }

    pub(super) fn auto_update_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).auto_update();

        super::rows::switch_row("auto-update", t!("settings-auto-update"), on, cx)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_auto_update(!on, cx));
            }))
            .into_any_element()
    }

    pub(super) fn channel_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let current = self.settings.read(cx).update_channel();

        let choices = segmented(
            "update-channel",
            Channel::ALL.map(|channel| (channel, channel.label())),
            current,
            cx.listener(|this, channel: &Channel, _, cx| {
                let channel = *channel;
                this.settings
                    .update(cx, |settings, cx| settings.set_update_channel(channel, cx));
            }),
        );

        self.row(
            t!("settings-update-channel"),
            choices
                .name(t!("settings-update-channel"))
                .into_any_element(),
        )
    }

    /// The row that opens a copy of the current log file in whatever the system reads text
    /// with. It is disabled when the platform names no state or cache folder to log into.
    pub(super) fn log_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let path = state::log_file();

        outward("open-log", t!("settings-log-open"), None, cx)
            .disabled(path.is_none())
            .on_click(move |_, _, cx| {
                let Some(path) = &path else { return };
                if let Err(error) = snapshot(path).and_then(open::that_detached) {
                    log::warn!(
                        "settings: cannot open a copy of {}: {error}",
                        path.display()
                    );
                    state::Toasts::about(
                        state::Outcome::Failed,
                        "toast-open-failed",
                        t!("settings-log-open"),
                        cx,
                    );
                }
            })
            .into_any_element()
    }

    pub(super) fn license_row(&self, cx: &mut Context<Self>) -> AnyElement {
        outward(
            "license",
            t!("settings-license"),
            Some(t!("settings-license-short")),
            cx,
        )
        .on_click(|_, _, cx| cx.open_url(LICENSE_URL))
        .into_any_element()
    }

    pub(super) fn source_row(&self, cx: &mut Context<Self>) -> AnyElement {
        outward("source", t!("settings-source"), None, cx)
            .on_click(|_, _, cx| cx.open_url(SOURCE_URL))
            .into_any_element()
    }

    pub(super) fn website_row(&self, cx: &mut Context<Self>) -> AnyElement {
        outward("website", t!("settings-website"), None, cx)
            .on_click(|_, _, cx| cx.open_url(WEBSITE_URL))
            .into_any_element()
    }

    pub(super) fn issues_row(&self, cx: &mut Context<Self>) -> AnyElement {
        outward("issues", t!("settings-issues"), None, cx)
            .on_click(|_, _, cx| cx.open_url(ISSUES_URL))
            .into_any_element()
    }

    /// Opens About with the round badge and bare mark, the name, and the version with its
    /// commit and update channel, centred above the cards.
    pub(super) fn mark(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let badge = theme.metrics.cover * BADGE;
        let version: SharedString = match state::commit() {
            Some(commit) => t!(
                "settings-about-version-commit",
                version = state::version(),
                commit = commit
            ),
            None => t!("settings-about-version", version = state::version()),
        };

        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .child(
                div()
                    .size(badge)
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.secondary)
                    .child(img(sharp_mark(badge * MARK_IN_BADGE)).size(badge * MARK_IN_BADGE)),
            )
            .child(
                div()
                    .id("settings-about-name")
                    .role(gpui::accesskit::Role::Heading)
                    .aria_level(2)
                    .aria_label(t!("common-maple"))
                    .text_size(theme.text(Text::Title))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("common-maple")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(theme.text(Text::Small))
                    .text_color(theme.muted_foreground)
                    .child(ui::spoken("settings-version-value", version))
                    .when(state::updates_itself(), |this| {
                        this.child(
                            div()
                                .px_2()
                                .rounded_full()
                                .bg(theme.secondary)
                                .border_1()
                                .border_color(theme.border)
                                .child(self.settings.read(cx).update_channel().label()),
                        )
                    }),
            )
    }

    pub(super) fn notice(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();

        div()
            .id("settings-notice")
            .role(gpui::accesskit::Role::Paragraph)
            .aria_label(t!("settings-notice"))
            .text_color(theme.muted_foreground)
            .text_size(theme.text(Text::Small))
            .child(t!("settings-notice"))
    }

    /// The people in the project's history with their commit counts, as a card of initials
    /// circles. Nothing is drawn when the build could not read the history.
    pub(super) fn contributors(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let people = parse_shortlog(built::LOG);
        if people.is_empty() {
            return None;
        }
        let theme = *cx.theme();
        let count = people.len();

        Some(
            div()
                .flex()
                .flex_col()
                .child(
                    group_heading(t!("settings-about-contributors"), cx)
                        .id("settings-about-contributors")
                        .role(gpui::accesskit::Role::Heading)
                        .aria_level(2)
                        .aria_label(t!("settings-about-contributors")),
                )
                .child(super::rows::tiles(people.into_iter().enumerate().map(
                    |(index, person)| {
                        let tile = super::rows::tile_corners(index, count, cx);
                        let commits = t!("settings-contributor-commits", count = person.commits);
                        let profile = person
                            .login
                            .as_ref()
                            .map(|login| format!("https://github.com/{login}"));
                        let linked = profile.is_some();
                        let row = div()
                            .id(("contributor", index))
                            .role(match linked {
                                true => gpui::accesskit::Role::Link,
                                false => gpui::accesskit::Role::ListItem,
                            })
                            .aria_label(person.name.clone())
                            .group("contributor")
                            .when_some(profile, |row, profile| {
                                row.cursor_pointer()
                                    .on_click(move |_, _, cx| cx.open_url(&profile))
                            })
                            .aria_description(commits.clone())
                            .aria_position_in_set(index + 1)
                            .aria_size_of_set(count)
                            .flex()
                            .items_center()
                            .gap_3()
                            .h(theme.metrics.list_row)
                            .child(
                                div()
                                    .size(theme.metrics.thumb)
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .bg(theme.primary)
                                    .text_color(theme.primary_foreground)
                                    .text_size(theme.text(Text::Label))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(person.initials()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .when(linked, |name| {
                                        name.group_hover("contributor", |style| style.underline())
                                    })
                                    .child(person.name),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_size(theme.text(Text::Label))
                                    .text_color(theme.muted_foreground)
                                    .child(commits),
                            );
                        super::rows::surface(row, &tile, cx)
                    },
                ))),
        )
    }
}

/// The GitHub login in the `[id+]login@users.noreply.github.com` address GitHub commits with.
fn github_login(mail: &str) -> Option<String> {
    let local = mail.strip_suffix("@users.noreply.github.com")?;
    let login = local.rsplit_once('+').map_or(local, |(_, login)| login);
    (!login.is_empty()).then(|| login.to_owned())
}

/// Notepad on Windows refuses a file that Maple still writes to, so the button opens a copy.
/// `File::open` shares write access, and `fs::copy` documents no share mode.
fn snapshot(log: &Path) -> io::Result<PathBuf> {
    let copy = log.with_file_name("maple.copy.log");
    io::copy(&mut File::open(log)?, &mut File::create(&copy)?)?;
    Ok(copy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortlog_gives_names_and_counts() {
        let log = "   412\tVenipa <a@b.c>\n     3\tdependabot[bot] <x@y.z>\n     2\tAda Lovelace <ada@users.noreply.github.com>\n     1\tVenipa <17952364+Venipa@users.noreply.github.com>\n\nnoise\n";
        let people = parse_shortlog(log);
        assert_eq!(
            people,
            [
                Contributor {
                    name: "Venipa".into(),
                    commits: 413,
                    login: Some("Venipa".into()),
                },
                Contributor {
                    name: "Ada Lovelace".into(),
                    commits: 2,
                    login: Some("ada".into()),
                },
            ]
        );
        assert_eq!(people[1].initials(), "AL");
        assert!(parse_shortlog("").is_empty());
    }
}

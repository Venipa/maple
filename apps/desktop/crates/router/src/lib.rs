mod link;
mod navigation;

pub use link::Link;
pub use navigation::{Navigation, NavigationEvent};

use gpui::{App, AppContext as _, Entity, Global, SharedString};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
/// One pill tab of the library page, in the order the pills show them. Artists lists the merged
/// library artists of every source, Subscriptions the channels the account follows, and Uploads
/// what the account uploaded.
pub enum LibraryTab {
    Playlists,
    Songs,
    Albums,
    Artists,
    Subscriptions,
    Uploads,
}

impl LibraryTab {
    /// The tabs, left to right.
    pub const ALL: [Self; 6] = [
        Self::Playlists,
        Self::Songs,
        Self::Albums,
        Self::Artists,
        Self::Subscriptions,
        Self::Uploads,
    ];

    /// The tabs of a page that lists only the files on this computer.
    pub const LOCAL: [Self; 4] = [Self::Playlists, Self::Songs, Self::Albums, Self::Artists];

    /// The id the tab is announced and stored by.
    pub fn id(self) -> &'static str {
        match self {
            Self::Playlists => "playlists",
            Self::Songs => "songs",
            Self::Albums => "albums",
            Self::Artists => "artists",
            Self::Subscriptions => "subscriptions",
            Self::Uploads => "uploads",
        }
    }

    /// The Fluent key of the tab's name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Playlists => "nav-playlists",
            Self::Songs => "nav-songs",
            Self::Albums => "nav-albums",
            Self::Artists => "nav-artists",
            Self::Subscriptions => "nav-subscriptions",
            Self::Uploads => "nav-uploads",
        }
    }

    /// The glyph of what the tab lists, the same one a pin of that kind falls back to.
    pub const fn icon(self) -> &'static str {
        match self {
            Self::Songs => ui::PinKind::Song.icon(),
            Self::Albums => ui::PinKind::Album.icon(),
            Self::Playlists => ui::PinKind::Playlist.icon(),
            Self::Artists => ui::PinKind::Artist.icon(),
            Self::Subscriptions => ui::PinKind::Artist.icon(),
            Self::Uploads => "icons/upload.svg",
        }
    }
}

/// A row the sidebar can hide from Settings. Library opens the pill tabs of the merged streaming
/// and local library, and On this computer the same tabs over the local files only. History and
/// Settings always sit in the account menu, so Settings stays out of the sidebar until asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavEntry {
    Home,
    Explore,
    Library,
    Local,
    History,
    Settings,
    Pins,
}

impl NavEntry {
    pub const ALL: [Self; 7] = [
        Self::Home,
        Self::Explore,
        Self::Library,
        Self::Local,
        Self::History,
        Self::Settings,
        Self::Pins,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Explore => "explore",
            Self::Library => "library",
            Self::Local => "local",
            Self::History => "history",
            Self::Settings => "settings",
            Self::Pins => "sidebar-pins",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "nav-home",
            Self::Explore => "nav-explore",
            Self::Library => "nav-library",
            Self::Local => "nav-local",
            Self::History => "nav-history",
            Self::Settings => "nav-settings",
            Self::Pins => "nav-pinned",
        }
    }

    /// Whether the row stays out of the sidebar until the listener adds it, rather than showing
    /// until hidden.
    pub fn optional(self) -> bool {
        matches!(self, Self::Settings)
    }
}

/// A page Maple can open on at launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Explore,
    Library,
    Local,
    History,
}

impl Screen {
    pub const ALL: [Self; 5] = [
        Self::Home,
        Self::Explore,
        Self::Library,
        Self::Local,
        Self::History,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Explore => "explore",
            Self::Library => "library",
            Self::Local => "local",
            Self::History => "history",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "nav-home",
            Self::Explore => "nav-explore",
            Self::Library => "nav-library",
            Self::Local => "nav-local",
            Self::History => "nav-history",
        }
    }

    /// The screen a stored id names. The four library pages and the local music screen became
    /// tabs of Library, so their old ids open there.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "imported" | "songs" | "albums" | "playlists" | "artists" => Some(Self::Library),
            id => Self::ALL.into_iter().find(|screen| screen.id() == id),
        }
    }

    pub fn destination(self) -> Destination {
        match self {
            Self::Home => Destination::Home,
            Self::Explore => Destination::Explore,
            Self::Library => Destination::Library(LibraryTab::Playlists),
            Self::Local => Destination::Local(LibraryTab::Songs),
            Self::History => Destination::History,
        }
    }
}

/// One page of settings. The first fourteen are sections of the seven groups of the settings
/// rail, each group showing its sections one after another on one scrolling page, and the last
/// is a drill-in that opens from a row on its parent page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    Account,
    General,
    Appearance,
    PlayerBar,
    Immersive,
    Lyrics,
    Playback,
    Sound,
    Storage,
    Discord,
    Scrobbling,
    Sessions,
    About,
    Keybinds,
    LyricsSources,
}

impl SettingsPage {
    /// Every page, the sections first and the drill-in after them.
    pub const ALL: [Self; 15] = [
        Self::Account,
        Self::General,
        Self::Appearance,
        Self::PlayerBar,
        Self::Immersive,
        Self::Lyrics,
        Self::Playback,
        Self::Sound,
        Self::Storage,
        Self::Discord,
        Self::Scrobbling,
        Self::Sessions,
        Self::About,
        Self::Keybinds,
        Self::LyricsSources,
    ];

    /// The icon before the page's name in the settings dialog's list.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Account => "icons/circle-user-round.svg",
            Self::General => "icons/settings.svg",
            Self::Appearance => "icons/palette.svg",
            Self::PlayerBar => "icons/rectangle-ellipsis.svg",
            Self::Immersive => "icons/disc-3.svg",
            Self::Lyrics | Self::LyricsSources => "icons/mic-vocal.svg",
            Self::Playback => "icons/play.svg",
            Self::Sound => "icons/volume-2.svg",
            Self::Storage => "icons/download.svg",
            Self::Discord => "icons/radio.svg",
            Self::Scrobbling => "icons/list-music.svg",
            Self::Sessions => "icons/users-round-collaboration.svg",
            Self::About => "icons/info.svg",
            Self::Keybinds => "icons/keyboard.svg",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::PlayerBar => "player-bar",
            Self::Immersive => "immersive",
            Self::Lyrics => "lyrics",
            Self::Playback => "playback",
            Self::Sound => "sound",
            Self::Storage => "storage",
            Self::Discord => "discord",
            Self::Scrobbling => "scrobbling",
            Self::Sessions => "sessions",
            Self::About => "about",
            Self::Keybinds => "keybinds",
            Self::LyricsSources => "lyrics-sources",
        }
    }

    /// The Fluent key of the page's name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Account => "settings-page-account",
            Self::General => "settings-page-general",
            Self::Appearance => "settings-page-appearance",
            Self::PlayerBar => "settings-page-player-bar",
            Self::Immersive => "settings-page-immersive",
            Self::Lyrics => "settings-page-lyrics",
            Self::Playback => "settings-page-playback",
            Self::Sound => "settings-page-sound",
            Self::Storage => "settings-page-storage",
            Self::Discord => "settings-page-discord",
            Self::Scrobbling => "settings-page-scrobbling",
            Self::Sessions => "settings-page-sessions",
            Self::About => "settings-page-about",
            Self::Keybinds => "settings-page-shortcuts",
            Self::LyricsSources => "settings-lyrics-sources",
        }
    }

    /// The page a drill-in returns to, or `None` for a section of a group.
    pub fn parent(self) -> Option<Self> {
        match self {
            Self::LyricsSources => Some(Self::Lyrics),
            _ => None,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.id() == id)
    }

    /// The group the page shows in. A drill-in belongs to its parent's group.
    pub fn tab(self) -> SettingsTab {
        match self {
            Self::Account | Self::General => SettingsTab::Account,
            Self::About => SettingsTab::About,
            Self::Appearance | Self::PlayerBar | Self::Immersive => SettingsTab::Appearance,
            Self::Lyrics | Self::LyricsSources => SettingsTab::Lyrics,
            Self::Playback | Self::Sound | Self::Storage => SettingsTab::Playback,
            Self::Discord | Self::Scrobbling | Self::Sessions => SettingsTab::Integrations,
            Self::Keybinds => SettingsTab::Shortcuts,
        }
    }
}

/// One group of the settings rail. A group is one scrolling page of its sections, each a page of
/// settings under its own title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    Account,
    Playback,
    Lyrics,
    Appearance,
    Integrations,
    Shortcuts,
    About,
}

impl SettingsTab {
    /// Every group, in the order the rail shows them. About is pinned to the rail's foot.
    pub const ALL: [Self; 7] = [
        Self::Account,
        Self::Playback,
        Self::Lyrics,
        Self::Appearance,
        Self::Integrations,
        Self::Shortcuts,
        Self::About,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::Playback => "playback",
            Self::Lyrics => "lyrics",
            Self::Appearance => "appearance",
            Self::Integrations => "integrations",
            Self::Shortcuts => "shortcuts",
            Self::About => "about",
        }
    }

    /// The Fluent key of the group's name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Account => "settings-page-account",
            Self::Playback => "settings-page-playback",
            Self::Lyrics => "settings-page-lyrics",
            Self::Appearance => "settings-page-appearance",
            Self::Integrations => "settings-tab-integrations",
            Self::Shortcuts => "settings-page-shortcuts",
            Self::About => "settings-page-about-maple",
        }
    }

    /// The icon before the group's name in the rail, and beside a search result found in it.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Account => "icons/circle-user-round.svg",
            Self::Playback => "icons/play.svg",
            Self::Lyrics => "icons/mic-vocal.svg",
            Self::Appearance => "icons/palette.svg",
            Self::Integrations => "icons/link.svg",
            Self::Shortcuts => "icons/keyboard.svg",
            Self::About => "icons/info.svg",
        }
    }

    /// The pages the group shows, top to bottom. The first is the one the group opens on.
    pub fn sections(self) -> &'static [SettingsPage] {
        match self {
            Self::Account => &[SettingsPage::Account, SettingsPage::General],
            Self::Playback => &[
                SettingsPage::Playback,
                SettingsPage::Sound,
                SettingsPage::Storage,
            ],
            Self::Lyrics => &[SettingsPage::Lyrics],
            Self::Appearance => &[
                SettingsPage::Appearance,
                SettingsPage::PlayerBar,
                SettingsPage::Immersive,
            ],
            Self::Integrations => &[
                SettingsPage::Discord,
                SettingsPage::Scrobbling,
                SettingsPage::Sessions,
            ],
            Self::Shortcuts => &[SettingsPage::Keybinds],
            Self::About => &[SettingsPage::About],
        }
    }

    /// The page the group opens on, at its top.
    pub fn lead(self) -> SettingsPage {
        self.sections()[0]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Home,
    /// New releases, charts and moods and genres.
    Explore,
    History,
    Library(LibraryTab),
    /// The library pages over the files on this computer only.
    Local(LibraryTab),
    Album(SharedString),
    Song(SharedString),
    Playlist(SharedString),
    Artist(SharedString),
    User(SharedString),
    Genre(SharedString),
    Search,
    Settings(SettingsPage),
    /// The equalizer's own settings page, opened from Sound.
    Equalizer,
}

impl From<&ui::Pin> for Destination {
    fn from(pin: &ui::Pin) -> Self {
        let id = SharedString::from(pin.id.clone());
        match pin.kind {
            ui::PinKind::Album => Destination::Album(id),
            ui::PinKind::Artist => Destination::Artist(id),
            ui::PinKind::Playlist => Destination::Playlist(id),
            ui::PinKind::Song => Destination::Song(id),
            ui::PinKind::Liked => Destination::Library(LibraryTab::Songs),
        }
    }
}

impl Destination {
    /// Whether the sidebar row leading to `self` is lit while `other` is open. Every settings page
    /// lights the one Settings row, and every other row is lit only on its own page.
    pub fn same_section(&self, other: &Destination) -> bool {
        (self.in_settings() && other.in_settings())
            || matches!(
                (self, other),
                (Destination::Library(_), Destination::Library(_))
                    | (Destination::Local(_), Destination::Local(_))
            )
            || self == other
    }

    /// Whether this destination is a settings page, the equalizer included.
    pub fn in_settings(&self) -> bool {
        matches!(self, Destination::Settings(_) | Destination::Equalizer)
    }

    /// The settings page a drill-in's back button returns to. Only drill-ins have one.
    pub fn parent(&self) -> Option<Destination> {
        match self {
            Destination::Equalizer => Some(Destination::Settings(SettingsPage::Sound)),
            Destination::Settings(page) => page.parent().map(Destination::Settings),
            _ => None,
        }
    }

    /// The tabbed page this destination belongs to: the page itself, or a drill-in's parent.
    pub fn settings_page(&self) -> Option<SettingsPage> {
        match self {
            Destination::Equalizer => Some(SettingsPage::Sound),
            Destination::Settings(page) => Some(page.parent().unwrap_or(*page)),
            _ => None,
        }
    }

    /// Whether this page shows provider data that Refresh can load again. Settings and search
    /// have nothing to reload, so they get no refresh button.
    pub fn refreshes(&self) -> bool {
        !matches!(
            self,
            Destination::Search | Destination::Settings(_) | Destination::Equalizer
        )
    }
}

#[derive(Clone)]
struct Router(Entity<Navigation>);

impl Global for Router {}

pub fn init(start: Destination, cx: &mut App) {
    let navigation = cx.new(|_| Navigation::new(start));
    cx.set_global(Router(navigation));
}

pub fn trail(cx: &App) -> Entity<Navigation> {
    cx.global::<Router>().0.clone()
}

pub fn navigate(destination: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.go(destination, cx));
}

/// Replaces the current destination so Back and Forward do not revisit a page that disappeared.
pub fn replace(destination: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.replace(destination, cx));
}

/// Follows a page to its new id, on show and in the way back.
pub fn rename(from: Destination, to: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.rename(&from, &to, cx));
}

pub fn back(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.back(cx));
}

pub fn forward(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.forward(cx));
}

/// Steps up from a drill-in to `parent`, going back when it is the page before so the history
/// holds no loop, and replacing the drill-in otherwise.
pub fn up(parent: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.up(parent, cx));
}

/// Opens settings on the page they last showed, or on General the first time.
pub fn open_settings(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.open_settings(cx));
}

/// Leaves settings for the music page shown before them.
pub fn leave_settings(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.leave_settings(cx));
}

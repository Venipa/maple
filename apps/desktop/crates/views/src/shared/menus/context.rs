use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, ClickEvent, ClipboardItem, Entity, FontWeight, Pixels, SharedString, Window, div, px,
};
use i18n::t;
use music::{Album, GenreItem, MediaKind, Playlist, SavedArtist, Track};
use router::{Destination, navigate};
use state::{
    Addition, Collection, Detail, History, Library, LibraryPart, LibraryState, Maple, Origin,
    Outcome, Playback, Progress, QueuePlacement, Shelf, Toasts,
};
use ui::{
    ActiveTheme as _, ArrowRing, Artwork, Button, Menu, MenuItem, MenuSearch, Pin, PinKind,
    Scrollbar, Spinner, SubmenuState, Text,
};

use crate::shared::blend;
use crate::shared::confirm::Confirm;
use crate::shared::local;
use crate::shared::pins::Pinned as _;
use crate::shared::playlist_editor::{Edit, PlaylistEditor};
use crate::shared::smart_playlist::{SmartEdit, SmartPlaylistEditor};
use crate::shared::subscribe::subscribable;
use crate::shared::tag_editor::TagEditor;

/// The narrowest the menu of one song, album, artist or playlist gets, which is wide enough for
/// English. A locale with longer labels widens the menu to fit them.
const ITEM_MENU_WIDTH: Pixels = px(196.);

/// How narrow the menu of a song or a selection of songs can get: its header holds a cover beside
/// the title, and a selection's labels carry the count.
const SELECTION_MENU_WIDTH: Pixels = px(248.);

/// The side of the cover in a song menu's header.
const HEADER_COVER: Pixels = px(40.);

/// The side of the spinner at the end of a playlist row, smaller than the row's cover.
const ROW_SPINNER: Pixels = px(12.);

/// Something a context menu can open on, wherever it was clicked.
#[derive(Clone)]
pub(crate) enum Item {
    Album(Album),
    Playlist(Playlist),
    Artist(SavedArtist),
    Track(Track),
}

impl Item {
    /// The item behind a shelf card; a genre has no menu.
    pub(crate) fn of(item: &GenreItem) -> Option<Self> {
        match item {
            GenreItem::Album(album) => Some(Self::Album(album.clone())),
            GenreItem::Playlist(playlist) => Some(Self::Playlist(playlist.clone())),
            GenreItem::Artist(artist) => Some(Self::Artist(artist.clone())),
            GenreItem::Track(track) => Some(Self::Track(track.clone())),
            GenreItem::Genre(_) => None,
        }
    }

    /// The item's menu. Its submenus keep their state in `menus`.
    pub(crate) fn menu(
        &self,
        menus: &ItemMenu,
        playback: Entity<Playback>,
        opened_here: bool,
        cx: &App,
    ) -> Menu {
        match self {
            Self::Album(album) => album_menu(album.clone(), playback, menus, cx),
            Self::Playlist(playlist) => playlist_menu(playlist.clone(), playback, menus, cx),
            Self::Artist(artist) => artist_menu(artist.clone(), playback, opened_here, cx),
            Self::Track(track) => menus.for_track(track, cx),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct TrackColumns {
    pub album: bool,
    pub artists: bool,
}

#[derive(Clone)]
pub(crate) struct ItemMenu {
    playlist_submenu: SubmenuState,
    artist_submenu: SubmenuState,
    playlist_scrollbar: Entity<Scrollbar>,
    playlist_search: MenuSearch,
}

impl ItemMenu {
    pub fn new(playlist_scrollbar: Entity<Scrollbar>, cx: &mut App) -> Self {
        Self {
            playlist_submenu: SubmenuState::default(),
            artist_submenu: SubmenuState::default(),
            playlist_scrollbar,
            playlist_search: MenuSearch::new("menu-search-playlists", cx),
        }
    }

    pub fn reset(&self, cx: &App) {
        self.playlist_submenu.reset();
        self.playlist_search.reset();
        self.artist_submenu.reset();
        self.playlist_scrollbar
            .read(cx)
            .scroll()
            .set_offset(gpui::Point::default());
    }

    pub fn for_track(&self, track: &Track, cx: &App) -> Menu {
        self.build(
            std::slice::from_ref(track),
            None,
            None,
            None,
            TrackColumns::default(),
            cx,
        )
    }

    pub fn for_table_tracks(&self, tracks: &[Track], columns: TrackColumns, cx: &App) -> Menu {
        self.build(tracks, None, None, None, columns, cx)
    }

    pub fn for_album_tracks(
        &self,
        tracks: &[Track],
        album_id: &str,
        columns: TrackColumns,
        cx: &App,
    ) -> Menu {
        self.build(tracks, None, None, Some(album_id), columns, cx)
    }

    pub fn for_playlist_tracks(
        &self,
        tracks: &[Track],
        detail: Entity<Detail>,
        columns: TrackColumns,
        cx: &App,
    ) -> Menu {
        let held: Vec<Track> = tracks
            .iter()
            .filter(|track| track.id.is_some())
            .cloned()
            .collect();
        let count = tracks.len();
        // A playlist that picks its own tracks offers no removal at all.
        if detail
            .read(cx)
            .playlist()
            .is_some_and(|playlist| playlist.read_only)
        {
            return self.build(tracks, None, None, None, columns, cx);
        }
        let remove = match held.is_empty() {
            true => MenuItem::new(
                "remove-from-playlist",
                t!("menu-remove-tracks-from-playlist", count = count),
            )
            .icon("icons/x.svg")
            .disabled(),
            false => MenuItem::new(
                "remove-from-playlist",
                t!("menu-remove-tracks-from-playlist", count = count),
            )
            .icon("icons/x.svg")
            .on_click(move |_, _, cx| {
                detail.update(cx, |detail, cx| {
                    detail.remove_tracks_from_playlist(held.clone(), cx)
                });
            }),
        };
        self.build(tracks, Some(remove), None, None, columns, cx)
    }

    pub fn for_history_tracks(
        &self,
        tracks: &[Track],
        history: Entity<History>,
        columns: TrackColumns,
        cx: &App,
    ) -> Menu {
        let held = tracks.to_vec();
        let forget = MenuItem::new(
            "remove-from-history",
            t!("menu-remove-tracks-from-history", count = tracks.len()),
        )
        .icon("icons/trash-2.svg")
        .on_click(move |_, _, cx| {
            history.update(cx, |history, cx| {
                for track in &held {
                    history.remove(track, cx);
                }
            });
        });
        self.build(tracks, None, Some(forget), None, columns, cx)
    }

    /// The entry that merges an owned playlist into another one, picked in its submenu. There is
    /// none for a playlist that follows rules, nor while there is no other to merge it into.
    fn merge_item(&self, playlist: &Playlist, cx: &App) -> Option<MenuItem> {
        let library = Maple::global(cx).library.read(cx);
        let others: Vec<Playlist> = blend::joined(library, LibraryState::playlists)
            .iter()
            .filter(|other| other.owned && !other.read_only && other.id != playlist.id)
            .cloned()
            .collect();
        if playlist.read_only || others.is_empty() {
            return None;
        }
        let busy = library.changing_playlists().is_some();
        let query = self.playlist_search.query(cx);
        let found: Vec<Playlist> = others
            .into_iter()
            .filter(|other| other.name.to_lowercase().contains(&query))
            .collect();
        let menu = Menu::new("merge-submenu")
            .w(px(220.))
            .max_h(px(360.))
            .scrollbar(self.playlist_scrollbar.clone())
            .search(self.playlist_search.clone())
            .when(found.is_empty(), |menu| {
                menu.item(
                    MenuItem::new("no-matching-playlists", t!("search-no-matches")).disabled(),
                )
            })
            .items(found.into_iter().map(|into| {
                let item = MenuItem::new(format!("merge-into-{}", into.id), into.name.clone())
                    .artwork(into.cover.clone())
                    .when(into.track_count > 0, |item| {
                        item.value(t!(
                            "playlist-merge-songs",
                            count = into.track_count as usize
                        ))
                    });
                if busy {
                    return item.disabled();
                }
                let from = playlist.clone();
                item.on_click(move |_, window, cx| {
                    let edit = Edit::Merge {
                        from: from.clone(),
                        into: into.clone(),
                    };
                    PlaylistEditor::open(edit, window, cx);
                })
            }));
        Some(
            MenuItem::new("merge-playlist", t!("menu-merge-playlist"))
                .icon("icons/list-music.svg")
                .submenu(menu, self.playlist_submenu.clone()),
        )
    }

    /// The Save to submenu for `addition`: the `lead` rows, New playlist, then the playlists the
    /// listener can add to, the streaming ones first. Someone else's playlist takes no files,
    /// since only this device has them. The lead rows hide while a search narrows the playlists.
    /// A playlist holding every named track is checked, and picking it takes the tracks out
    /// again with the menu left open. An album is never checked, since its tracks are only read
    /// once it is added, and picking a playlist for it closes the menu. While a playlist change
    /// runs every playlist is disabled, and the ones it touches show a spinner.
    pub(crate) fn playlist_rows(&self, addition: Addition, lead: Vec<MenuItem>, cx: &App) -> Menu {
        let library = Maple::global(cx).library.clone();
        let files = match &addition {
            Addition::Tracks(tracks) => tracks
                .iter()
                .any(|track| track.id.as_deref().is_some_and(music::is_local_id)),
            Addition::Album(id) => music::is_local_id(id),
        };
        let playlists: Vec<Playlist> = blend::joined(library.read(cx), LibraryState::playlists)
            .iter()
            .filter(|playlist| playlist.takes_tracks() && (playlist.owned || !files))
            .cloned()
            .collect();
        // each row's click holds the tracks, and a queue saved whole can be long
        let tracks: Rc<[Track]> = match &addition {
            Addition::Tracks(tracks) => tracks.as_slice().into(),
            Addition::Album(_) => Rc::default(),
        };
        let album = matches!(addition, Addition::Album(_));
        let changing = library.read(cx).changing_playlists();
        let created = addition.clone();
        let new_playlist = MenuItem::new("new-playlist", t!("menu-new-playlist"))
            .icon("icons/plus.svg")
            .on_click(move |_, window, cx| {
                let addition = created.clone();
                PlaylistEditor::open(Edit::Create { addition }, window, cx);
            });
        if playlists.is_empty() {
            let waiting = blend::waiting(library.read(cx), LibraryPart::Playlists, cx);
            Menu::new("playlist-submenu")
                .w(gpui::px(220.))
                .items(lead)
                .item(new_playlist)
                .item(MenuItem::separator("playlist-separator"))
                .item(match waiting {
                    true => MenuItem::new("playlists-loading", t!("spinner-loading"))
                        .trailing(Spinner::new("playlists-loading-spinner").size(ROW_SPINNER))
                        .disabled(),
                    false => MenuItem::new("no-playlists", t!("menu-no-playlists")).disabled(),
                })
        } else {
            let query = self.playlist_search.query(cx);
            let searching = !query.is_empty();
            let found: Vec<Playlist> = playlists
                .into_iter()
                .filter(|playlist| playlist.name.to_lowercase().contains(&query))
                .collect();
            let unmatched = found.is_empty();
            Menu::new("playlist-submenu")
                .w(gpui::px(220.))
                .max_h(gpui::px(360.))
                .scrollbar(self.playlist_scrollbar.clone())
                .search(self.playlist_search.clone())
                .when(!searching, |menu| {
                    menu.items(lead)
                        .item(new_playlist)
                        .item(MenuItem::separator("playlist-separator"))
                })
                .when(unmatched, |menu| {
                    menu.item(
                        MenuItem::new("no-matching-playlists", t!("search-no-matches")).disabled(),
                    )
                })
                .items(found.into_iter().map(|playlist| {
                    let held = !tracks.is_empty()
                        && tracks
                            .iter()
                            .all(|track| holds(library.read(cx), &playlist.id, track));
                    let item =
                        MenuItem::new(format!("playlist-{}", playlist.id), playlist.name.clone())
                            .artwork(playlist.cover.clone())
                            .when(!album, MenuItem::stays_open);
                    if let Some(changing) = changing {
                        return match changing.contains(&playlist.id) {
                            true => item.trailing(
                                Spinner::new(SharedString::from(format!(
                                    "playlist-{}-changing",
                                    playlist.id
                                )))
                                .size(ROW_SPINNER),
                            ),
                            false => item.checked(held),
                        }
                        .disabled();
                    }
                    let item = item.checked(held);
                    if album {
                        let library = library.clone();
                        let addition = addition.clone();
                        return item.on_click(move |_, _, cx| {
                            library.update(cx, |library, cx| {
                                library.add_tracks_to_playlist(
                                    playlist.id.clone(),
                                    addition.clone(),
                                    cx,
                                )
                            });
                        });
                    }
                    match tracks.is_empty() {
                        true => item.disabled(),
                        false => {
                            let library = library.clone();
                            let tracks = tracks.clone();
                            item.on_click(move |_, _, cx| {
                                if held {
                                    library.update(cx, |library, cx| {
                                        library.remove_tracks_from_playlist(
                                            playlist.id.clone(),
                                            tracks.to_vec(),
                                            cx,
                                        )
                                    });
                                    return;
                                }
                                let missing: Vec<Track> = tracks
                                    .iter()
                                    .filter(|track| !holds(library.read(cx), &playlist.id, track))
                                    .cloned()
                                    .collect();
                                if missing.is_empty() {
                                    return;
                                }
                                library.update(cx, |library, cx| {
                                    library.add_tracks_to_playlist(
                                        playlist.id.clone(),
                                        Addition::Tracks(missing),
                                        cx,
                                    )
                                });
                            })
                        }
                    }
                }))
        }
    }

    fn build(
        &self,
        tracks: &[Track],
        library_action: Option<MenuItem>,
        trailing: Option<MenuItem>,
        current_album: Option<&str>,
        columns: TrackColumns,
        cx: &App,
    ) -> Menu {
        let Some(track) = tracks.first() else {
            return Menu::new("track-context-menu");
        };
        let count = tracks.len();
        let many = count > 1;
        let held: Vec<&str> = tracks
            .iter()
            .filter_map(|track| track.id.as_deref())
            .collect();
        let imported = !held.is_empty() && held.iter().all(|id| music::is_local_id(id));
        let addable: Vec<Track> = tracks
            .iter()
            .filter(|track| track.id.is_some())
            .cloned()
            .collect();
        // a mixed selection offers what its streaming songs can do, which is the download
        let ids: Vec<String> = held
            .iter()
            .filter(|id| imported || !music::is_local_id(id))
            .map(|&id| id.to_owned())
            .collect();
        let copy = (!many)
            .then(|| copy_link_item("copy-track-link", MediaKind::Track, track.id.as_deref(), cx));
        let queued: Vec<Track> = tracks
            .iter()
            .filter(|track| track.playable)
            .cloned()
            .collect();
        let next = queue_item(
            "play-next",
            t!("menu-play-next", count = count.max(1)),
            "icons/list-start.svg",
            &queued,
            QueuePlacement::Next,
        );
        let queue = queue_item(
            "add-to-queue",
            t!("menu-add-to-queue", count = count.max(1)),
            "icons/list-plus.svg",
            &queued,
            QueuePlacement::End,
        );
        let last = queue_item(
            "play-last",
            t!("menu-play-last", count = count.max(1)),
            "icons/list-end.svg",
            &queued,
            QueuePlacement::Last,
        );
        // A provider that lists no station tracks gets no station item at all, rather than one
        // that plays the seed and stops.
        let stations = Maple::global(cx).session.read(cx).capabilities().radio;
        let radio = match (many || !stations, track.id.is_some() && track.playable) {
            (true, _) => None,
            (false, true) => {
                let track = track.clone();
                Some(
                    MenuItem::new("song-radio", t!("menu-song-radio"))
                        .icon("icons/radio.svg")
                        .on_click(move |_, _, cx| {
                            let playback = Maple::global(cx).playback.clone();
                            playback.update(cx, |playback, cx| playback.play_radio(&track, cx));
                        }),
                )
            }
            (false, false) => Some(
                MenuItem::new("song-radio", t!("menu-song-radio"))
                    .icon("icons/radio.svg")
                    .disabled(),
            ),
        };
        let album = match (many, columns.album, track.album_id.clone()) {
            (true, _, _) | (false, true, _) => None,
            (false, false, Some(id)) if Some(id.as_str()) == current_album => None,
            (false, false, Some(id)) => Some(
                MenuItem::new("go-to-album", t!("menu-go-to-album"))
                    .icon("icons/disc-3.svg")
                    .on_click(move |_, _, cx| navigate(Destination::Album(id.clone().into()), cx)),
            ),
            (false, false, None) => Some(
                MenuItem::new("go-to-album", t!("menu-go-to-album"))
                    .icon("icons/disc-3.svg")
                    .disabled(),
            ),
        };

        let artists = track
            .artist_refs
            .iter()
            .filter_map(|artist| {
                let id = artist.id.clone()?;
                Some((artist.name.clone(), id))
            })
            .collect::<Vec<_>>();
        let artist = match (many, columns.artists, artists.len()) {
            (true, _, _) | (false, true, _) => None,
            (false, false, 0) => Some(
                MenuItem::new("go-to-artist", t!("menu-go-to-artist"))
                    .icon("icons/user.svg")
                    .disabled(),
            ),
            (false, false, 1) => {
                let id = artists[0].1.clone();
                Some(
                    MenuItem::new("go-to-artist", t!("menu-go-to-artist"))
                        .icon("icons/user.svg")
                        .on_click(move |_, _, cx| {
                            navigate(Destination::Artist(id.clone().into()), cx)
                        }),
                )
            }
            (false, false, _) => {
                let artist_menu = Menu::new("artist-submenu")
                    .w(gpui::px(220.))
                    .max_h(gpui::px(360.))
                    .items(artists.into_iter().map(|(name, id)| {
                        MenuItem::new(format!("artist-{id}"), name).on_click(move |_, _, cx| {
                            navigate(Destination::Artist(id.clone().into()), cx)
                        })
                    }));
                Some(
                    MenuItem::new("go-to-artist", t!("menu-go-to-artist"))
                        .icon("icons/user.svg")
                        .submenu(artist_menu, self.artist_submenu.clone()),
                )
            }
        };

        let details = match (many, track.id.clone()) {
            (true, _) => None,
            (false, Some(id)) => Some(
                MenuItem::new("view-details", t!("menu-view-details"))
                    .icon("icons/info.svg")
                    .on_click(move |_, _, cx| navigate(Destination::Song(id.clone().into()), cx)),
            ),
            (false, None) => Some(
                MenuItem::new("view-details", t!("menu-view-details"))
                    .icon("icons/info.svg")
                    .disabled(),
            ),
        };

        let pinnable = (!many).then(|| track.pin()).flatten();
        let edit = (!many && imported).then(|| {
            let track = track.clone();
            MenuItem::new("edit-tags", t!("tags-edit-title"))
                .icon("icons/pencil.svg")
                .on_click(move |_, window, cx| TagEditor::open(track.clone(), window, cx))
        });

        let delete_files = imported.then(|| {
            let ids = ids.clone();
            MenuItem::new(
                "delete-track-files",
                t!("menu-delete-track-files", count = count.max(1)),
            )
            .icon("icons/trash-2.svg")
            .on_click(move |_, _, cx| Confirm::delete_track_files(ids.clone(), cx))
        });

        let add_to_playlist = match addable.is_empty() {
            true => None,
            false => Some(
                MenuItem::new(
                    "add-to-playlist",
                    t!("menu-add-to-playlist", count = count.max(1)),
                )
                .icon("icons/square-plus.svg")
                .submenu(
                    self.playlist_rows(Addition::Tracks(addable), Vec::new(), cx),
                    self.playlist_submenu.clone(),
                ),
            ),
        };
        let tiles = track_tiles(tracks, &ids, imported, pinnable, cx);

        let head = TrackHead {
            cover: track.cover.clone(),
            title: match many {
                true => t!("menu-selection-title", count = count),
                false => track.name.clone().into(),
            },
            subtitle: (!many).then(|| SharedString::from(track.artists.clone())),
        };
        let menu = Menu::new("track-context-menu")
            .min_w(SELECTION_MENU_WIDTH)
            .header(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(head)
                    .when(!tiles.is_empty(), |this| this.child(Tiles(tiles))),
            )
            .relative();

        sections(
            menu,
            vec![
                vec![next, queue, last],
                add_to_playlist.into_iter().chain(radio).collect(),
                album.into_iter().chain(artist).collect(),
                library_action
                    .into_iter()
                    .chain(details)
                    .chain(edit)
                    .chain(copy)
                    .chain(delete_files)
                    .collect(),
                trailing.into_iter().collect(),
            ],
        )
    }
}

/// The song a menu is about, drawn on top of it: its cover beside the title and the artists, or
/// a count of songs over the first cover for a selection.
#[derive(IntoElement)]
struct TrackHead {
    cover: Option<String>,
    title: SharedString,
    subtitle: Option<SharedString>,
}

impl RenderOnce for TrackHead {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.theme();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .w_full()
            .child(
                Artwork::new(self.cover)
                    .size(HEADER_COVER)
                    .corner_radius(ui::tucked(theme.radius, window))
                    .flex_none(),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    // no width of its own, so a long title truncates instead of widening the menu
                    .w_0()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.popover_foreground)
                            .child(self.title),
                    )
                    .when_some(self.subtitle, |this, subtitle| {
                        this.child(
                            div()
                                .truncate()
                                .text_size(theme.text(Text::Small))
                                .text_color(theme.muted_foreground)
                                .child(subtitle),
                        )
                    }),
            )
    }
}

/// A queue item for the playable tracks of a selection. It is disabled when there are none, and
/// picking it uses the same placement path for one song and several.
fn queue_item(
    id: &'static str,
    label: SharedString,
    icon: &'static str,
    queued: &[Track],
    placement: QueuePlacement,
) -> MenuItem {
    let item = MenuItem::new(id, label).icon(icon);
    if queued.is_empty() {
        return item.disabled();
    }
    let queued = queued.to_vec();
    item.on_click(move |_, _, cx| {
        let playback = Maple::global(cx).playback.clone();
        playback.update(cx, |playback, cx| {
            playback.enqueue_tracks(queued.clone(), None, placement, cx);
        });
    })
}

/// Joins the non-empty groups of a menu with a separator between each.
fn sections(menu: Menu, groups: Vec<Vec<MenuItem>>) -> Menu {
    groups
        .into_iter()
        .filter(|group| !group.is_empty())
        .enumerate()
        .fold(menu, |menu, (index, group)| {
            match index {
                0 => menu,
                _ => menu.item(MenuItem::separator(format!("section-{index}"))),
            }
            .items(group)
        })
}

/// Starts the menu of one song, album, artist or playlist at the shared width, with `tiles` on
/// top when there are any.
fn item_shell(id: &'static str, tiles: Vec<Tile>) -> Menu {
    let menu = Menu::new(id).min_w(ITEM_MENU_WIDTH);
    match tiles.is_empty() {
        true => menu,
        false => menu.header(Tiles(tiles)),
    }
}

/// The entry that opens the page of the album or playlist a menu belongs to, named by the
/// Fluent `key`. It is left out while that page is the one on screen, as an artist's menu
/// leaves out its own.
fn open_item(destination: Destination, key: &'static str, cx: &App) -> Vec<MenuItem> {
    if router::trail(cx).read(cx).current() == destination {
        return Vec::new();
    }

    vec![
        MenuItem::new("open-page", i18n::lookup(key, None))
            .icon("icons/info.svg")
            .on_click(move |_, _, cx| navigate(destination.clone(), cx)),
    ]
}

/// One toggle of the tile row on top of an item menu. A tile with no click is drawn disabled.
struct Tile {
    id: &'static str,
    icon: &'static str,
    /// The Fluent key of the tooltip, which is also the name a screen reader announces.
    tip: &'static str,
    active: bool,
    /// Draws a download ring instead of the icon.
    ring: Option<Ring>,
    on_click: Option<TileClick>,
}

type TileClick = Rc<dyn Fn(&mut Window, &mut App) + 'static>;

/// A download ring drawn in place of a tile's icon, `done` of the way round or turning when the
/// amount is unknown. A failed download draws it in the danger color.
#[derive(Clone, Copy)]
struct Ring {
    done: Option<f32>,
    failed: bool,
}

impl Tile {
    fn new(id: &'static str, icon: &'static str, tip: &'static str) -> Self {
        Self {
            id,
            icon,
            tip,
            active: false,
            ring: None,
            on_click: None,
        }
    }

    fn active(mut self, active: bool) -> Self {
        self.active = active;
        self
    }

    fn ring(mut self, done: Option<f32>, failed: bool) -> Self {
        self.ring = Some(Ring { done, failed });
        self
    }

    fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl FluentBuilder for Tile {}

/// The row of toggles on top of an item menu: the favorite, the download and the pin. The tiles share the row evenly, only a tile that is on
/// has a fill, and they leave the menu open when picked.
#[derive(IntoElement)]
struct Tiles(Vec<Tile>);

impl RenderOnce for Tiles {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.theme();
        let tucked = ui::tucked(theme.radius, window);
        div()
            .flex()
            .flex_row()
            .w_full()
            .gap_1()
            .children(self.0.into_iter().map(|tile| {
                let Tile {
                    id,
                    icon,
                    tip,
                    active,
                    ring,
                    on_click,
                } = tile;
                Button::new(id)
                    .ghost()
                    .flex_1()
                    .min_w_0()
                    .rounded(tucked)
                    .tooltip_above(tip)
                    .toggled(active)
                    .when(active, |button| {
                        button.fill(theme.secondary_active, theme.secondary_hover)
                    })
                    .tint(match active {
                        true => theme.primary,
                        false => theme.popover_foreground,
                    })
                    .disabled(on_click.is_none())
                    .map(|button| match ring {
                        Some(Ring { done, failed }) => button.leading(
                            ArrowRing::new("tile-download-ring", done).color(match failed {
                                true => theme.danger,
                                false => theme.primary,
                            }),
                        ),
                        None => button.icon(icon),
                    })
                    .when_some(on_click, |button, click| {
                        button.on_click(move |_, window, cx| click(window, cx))
                    })
            }))
    }
}

/// The pin tile, lit while the item is pinned. It is disabled for an item whose provider the
/// app cannot name again after a restart.
fn pin_tile(pin: Pin, cx: &App) -> Tile {
    let pins = Maple::global(cx).pins.clone();
    let known = Maple::global(cx)
        .session
        .read(cx)
        .slug_for(&pin.id)
        .is_some();
    let pinned = pins.read(cx).holds(&pin, cx);
    Tile::new(
        "tile-pin",
        "icons/pin.svg",
        match pinned {
            true => "nav-unpin",
            false => "nav-pin",
        },
    )
    .active(pinned)
    .when(known, |tile| {
        tile.on_click(move |_, cx| pins.update(cx, |pins, cx| pins.toggle(pin.clone(), cx)))
    })
}

/// The heart tile, filled and lit while `saved`.
fn subscribe_tile(subscribed: bool) -> Tile {
    Tile::new(
        "tile-subscribe",
        match subscribed {
            true => "icons/user-check.svg",
            false => "icons/user-plus.svg",
        },
        match subscribed {
            true => "artist-unsubscribe",
            false => "artist-subscribe",
        },
    )
    .active(subscribed)
}

fn heart_tile(saved: bool) -> Tile {
    Tile::new(
        "tile-favorite",
        match saved {
            true => "icons/heart-filled.svg",
            false => "icons/heart.svg",
        },
        match saved {
            true => "menu-remove-from-library",
            false => "menu-add-to-library",
        },
    )
    .active(saved)
}

/// The tiles of a track menu. Several tracks are favorited unless every one of them is already,
/// in which case they are all taken out, and the download tile works the same way.
fn track_tiles(
    tracks: &[Track],
    ids: &[String],
    imported: bool,
    pin: Option<Pin>,
    cx: &App,
) -> Vec<Tile> {
    let library = Maple::global(cx).library.clone();
    let state = library.read(cx);
    let actionable = |pending: fn(&Library, &str) -> bool| -> Vec<Track> {
        tracks
            .iter()
            .filter(|track| track.id.as_deref().is_some_and(|id| !pending(state, id)))
            .cloned()
            .collect()
    };
    // A pending change already shows in the library, so the tiles light up for where the
    // tracks are headed and are only disabled until it lands, the way the track rows do.
    let named: Vec<&str> = tracks
        .iter()
        .filter_map(|track| track.id.as_deref())
        .collect();
    let every = |test: fn(&Library, &str) -> bool| {
        !named.is_empty() && named.iter().all(|id| test(state, id))
    };

    let favorable = actionable(Library::pending);
    let saved = every(Library::saved);
    let heart = heart_tile(saved).when(!favorable.is_empty(), |tile| {
        let library = library.clone();
        tile.on_click(move |_, cx| {
            library.update(cx, |library, cx| {
                if saved {
                    library.save_tracks(favorable.clone(), false, cx);
                    return;
                }
                let tracks = favorable
                    .iter()
                    .filter(|track| !track.id.as_deref().is_some_and(|id| library.saved(id)))
                    .cloned()
                    .collect();
                library.save_tracks(tracks, true, cx);
            });
        })
    });

    let download = (!ids.is_empty() && !imported)
        .then(|| track_download_tile(tracks, ids, cx))
        .flatten();

    [heart]
        .into_iter()
        .chain(download)
        .chain(pin.map(|pin| pin_tile(pin, cx)))
        .collect()
}

/// The download tile, drawn the way a detail page's download button is. It shows the plain
/// arrow until the download is asked for, then a ring that fills as it arrives, and a red ring
/// once it failed. Picking it starts the download, or retries a failed one, and once the
/// download is under way or in, picking it stops it and removes what arrived.
fn download_tile(
    progress: Option<Progress>,
    done: Option<f32>,
    start: impl Fn(&mut App) + 'static,
    remove: impl Fn(&mut App) + 'static,
) -> Tile {
    let tile = Tile::new(
        "tile-download",
        "icons/download.svg",
        match progress {
            None | Some(Progress::Failed) => "menu-download",
            Some(Progress::Waiting | Progress::Running) => "menu-downloading",
            Some(Progress::Done) => "menu-remove-download",
        },
    );
    match progress {
        None => tile.on_click(move |_, cx| start(cx)),
        Some(Progress::Failed) => tile
            .ring(Some(done.unwrap_or(0.)), true)
            .on_click(move |_, cx| start(cx)),
        Some(Progress::Waiting | Progress::Running) => tile
            .active(true)
            .ring(done, false)
            .on_click(move |_, cx| remove(cx)),
        Some(Progress::Done) => tile
            .active(true)
            .ring(Some(1.), false)
            .on_click(move |_, cx| remove(cx)),
    }
}

/// The download tile of a track selection. The selection reads as downloading while any track
/// is on its way, as in once every track is, and as failed when a track failed and none is
/// left running. Nothing shows for a provider that cannot download, unless something is there
/// to remove.
fn track_download_tile(tracks: &[Track], ids: &[String], cx: &App) -> Option<Tile> {
    let maple = Maple::global(cx);
    let downloads = maple.downloads.clone();
    let state = downloads.read(cx);
    let states: Vec<Option<Progress>> = ids.iter().map(|id| state.track(id)).collect();
    let progress = match () {
        () if states.iter().all(|state| *state == Some(Progress::Done)) => Some(Progress::Done),
        () if states.contains(&Some(Progress::Running)) => Some(Progress::Running),
        () if states.contains(&Some(Progress::Waiting)) => Some(Progress::Waiting),
        () if states.contains(&Some(Progress::Failed)) => Some(Progress::Failed),
        () => None,
    };
    if progress.is_none() && !maple.session.read(cx).capabilities().downloads {
        return None;
    }
    let done = match ids {
        [id] => state.fraction(id),
        _ => {
            let arrived: f32 = ids
                .iter()
                .map(|id| match state.has(id) {
                    true => 1.,
                    false => state.fraction(id).unwrap_or(0.),
                })
                .sum();
            Some(arrived / ids.len() as f32)
        }
    };
    let tracks = tracks.to_vec();
    let ids = ids.to_vec();
    let removing = downloads.clone();
    Some(download_tile(
        progress,
        done,
        move |cx| {
            downloads.update(cx, |downloads, cx| {
                downloads.download_tracks(tracks.clone(), cx)
            })
        },
        move |cx| removing.update(cx, |downloads, cx| downloads.remove_tracks(&ids, cx)),
    ))
}

/// The download tile of a whole album or playlist, offered while it holds a song that can be
/// downloaded. A playlist only in Maple can hold streaming songs, and a streaming one only files.
fn set_download_tile(saved: Saved, cx: &App) -> Option<Tile> {
    let (kind, id) = match &saved {
        Saved::Album(album) => (Collection::Album, album.id.clone()),
        Saved::Playlist(playlist) => (Collection::Playlist, playlist.id.clone()),
    };
    let maple = Maple::global(cx);
    let downloads = maple.downloads.clone();
    let progress = downloads.read(cx).set(kind, &id);
    let songs = maple
        .library
        .read(cx)
        .holds_any(&id, Shelf::Streaming)
        .unwrap_or_else(|| !music::is_local_id(&id));
    let offered = songs && maple.session.read(cx).capabilities().downloads;
    if progress.is_none() && !offered {
        return None;
    }
    let done = Some(downloads.read(cx).share(kind, &id));
    let removing = downloads.clone();
    Some(download_tile(
        progress,
        done,
        move |cx| {
            downloads.update(cx, |downloads, cx| match &saved {
                Saved::Album(album) => downloads.download_album_by_id(album, cx),
                Saved::Playlist(playlist) => downloads.download_playlist_by_id(playlist, cx),
            })
        },
        move |cx| removing.update(cx, |downloads, cx| downloads.remove_set(kind, &id, cx)),
    ))
}

/// The tiles of an album menu: the favorite, the download and the pin.
fn album_tiles(album: &Album, cx: &App) -> Vec<Tile> {
    let state = Maple::global(cx).library.read(cx);
    let saved = state.saved_album(&album.id);
    let heart = heart_tile(saved).when(!state.pending_album(&album.id), |tile| {
        let album = album.clone();
        tile.on_click(move |_, cx| {
            let library = Maple::global(cx).library.clone();
            library.update(cx, |library, cx| library.toggle_album(album.clone(), cx));
        })
    });

    [heart]
        .into_iter()
        .chain(set_download_tile(Saved::Album(album.clone()), cx))
        .chain(album.pin().map(|pin| pin_tile(pin, cx)))
        .collect()
}

/// Whether the playlist is known to hold `track`.
fn holds(library: &Library, playlist_id: &str, track: &Track) -> bool {
    track
        .id
        .as_deref()
        .and_then(|id| library.holds(playlist_id, id))
        .unwrap_or(false)
}

/// An album's menu, laid out like a track's: the tiles on top, then the album's page unless it
/// is open already, Add to playlist, the queue and the link. `menus` holds the playlist
/// submenu's state.
pub(crate) fn album_menu(
    album: Album,
    playback: Entity<Playback>,
    menus: &ItemMenu,
    cx: &App,
) -> Menu {
    let album_id = album.id.clone();
    let from = Origin::album(album_id.clone()).named(album.name.clone());
    let add_to_playlist = MenuItem::new(
        "add-album-to-playlist",
        t!("menu-add-to-playlist", count = 1),
    )
    .icon("icons/square-plus.svg")
    .submenu(
        menus.playlist_rows(Addition::Album(album_id.clone()), Vec::new(), cx),
        menus.playlist_submenu.clone(),
    );

    sections(
        item_shell("album-context-menu", album_tiles(&album, cx)),
        vec![
            open_item(
                Destination::Album(album_id.clone().into()),
                "menu-go-to-album",
                cx,
            ),
            vec![add_to_playlist],
            collection_queue_items(from, playback),
            vec![copy_link_item(
                "copy-album-link",
                MediaKind::Album,
                Some(&album_id),
                cx,
            )],
        ],
    )
}

/// The tiles of an artist menu: Subscribe where the account can subscribe to the artist, and
/// the pin.
fn artist_tiles(artist: &SavedArtist, cx: &App) -> Vec<Tile> {
    let maple = Maple::global(cx);
    let follow = subscribable(&artist.id, cx).then(|| {
        let state = maple.library.read(cx);
        let saved = state.saved_artist(&artist.id);
        subscribe_tile(saved).when(!state.pending_artist(&artist.id), |tile| {
            let artist = artist.clone();
            tile.on_click(move |_, cx| {
                let library = Maple::global(cx).library.clone();
                library.update(cx, |library, cx| library.toggle_artist(artist.clone(), cx));
            })
        })
    });
    follow
        .into_iter()
        .chain(artist.pin().map(|pin| pin_tile(pin, cx)))
        .collect()
}

/// An artist's menu: the tiles on top, then the artist page unless it is open already, playing
/// and queueing the artist, and the link.
pub(crate) fn artist_menu(
    artist: SavedArtist,
    playback: Entity<Playback>,
    opened_here: bool,
    cx: &App,
) -> Menu {
    let artist_id = artist.id.clone();
    let opened = artist_id.clone();
    let played = Origin::artist(artist_id.clone()).named(artist.name.clone());
    let queued_from = played.clone();
    let playing = playback.clone();

    let open = match opened_here {
        true => Vec::new(),
        false => vec![
            MenuItem::new("open-artist", t!("menu-go-to-artist"))
                .icon("icons/info.svg")
                .on_click(move |_, _, cx| navigate(Destination::Artist(opened.clone().into()), cx)),
        ],
    };

    sections(
        item_shell("artist-context-menu", artist_tiles(&artist, cx)),
        vec![
            open,
            vec![
                MenuItem::new("play-artist", t!("menu-play-artist"))
                    .icon("icons/play.svg")
                    .on_click(move |_, _, cx| {
                        playing.update(cx, |playback, cx| playback.play_origin(played.clone(), cx));
                    }),
            ]
            .into_iter()
            .chain(collection_queue_items(queued_from, playback))
            .collect(),
            vec![copy_link_item(
                "copy-artist-link",
                MediaKind::Artist,
                Some(&artist_id),
                cx,
            )],
        ],
    )
}

/// The tiles of a playlist menu: the heart that keeps someone else's playlist in the library,
/// the download and the pin.
fn playlist_tiles(playlist: &Playlist, cx: &App) -> Vec<Tile> {
    let kept = (!playlist.owned).then(|| {
        let saved = Maple::global(cx)
            .library
            .read(cx)
            .playlist(&playlist.id)
            .is_some();
        let playlist = playlist.clone();
        Tile::new(
            "tile-favorite",
            match saved {
                true => "icons/heart-filled.svg",
                false => "icons/heart.svg",
            },
            match saved {
                true => "menu-remove-playlist-from-library",
                false => "menu-add-playlist-to-library",
            },
        )
        .active(saved)
        .on_click(move |_, cx| {
            let library = Maple::global(cx).library.clone();
            library.update(cx, |library, cx| match saved {
                true => library.remove_playlist_from_library(playlist.id.clone(), cx),
                false => library.add_playlist_to_library(playlist.clone(), cx),
            });
        })
    });
    kept.into_iter()
        .chain(set_download_tile(Saved::Playlist(playlist.clone()), cx))
        .chain(playlist.pin().map(|pin| pin_tile(pin, cx)))
        .collect()
}

/// A playlist's menu: the tiles on top, then the playlist's page unless it is open already, the
/// queue, the owner's edits and the link.
pub(crate) fn playlist_menu(
    playlist: Playlist,
    playback: Entity<Playback>,
    menus: &ItemMenu,
    cx: &App,
) -> Menu {
    let from = Origin::playlist(playlist.id.clone()).named(playlist.name.clone());
    let copied = playlist.id.clone();
    let id = playlist.id.clone();
    let public = playlist.public;
    let imported = music::is_local_id(&playlist.id);
    let tiles = playlist_tiles(&playlist, cx);
    let visibility = (!imported).then(|| {
        MenuItem::new(
            "playlist-visibility",
            match public {
                true => t!("menu-make-playlist-private"),
                false => t!("menu-make-playlist-public"),
            },
        )
        .icon("icons/user.svg")
        .on_click({
            let id = id.clone();
            move |_, _, cx| {
                let library = Maple::global(cx).library.clone();
                library.update(cx, |library, cx| {
                    library.set_playlist_public(id.clone(), !public, cx)
                });
            }
        })
    });
    // Rules edit where the provider takes smart playlists and the account owns this one.
    let smart_rules = (playlist.owned
        && !imported
        && Maple::global(cx)
            .session
            .read(cx)
            .capabilities_of(Shelf::of(&playlist.id))
            .smart_playlists)
        .then(|| {
            MenuItem::new("smart-playlist-rules", t!("smart-rules-edit-title"))
                .icon("icons/list-plus.svg")
                .on_click({
                    let playlist = playlist.clone();
                    move |_, window, cx| {
                        SmartPlaylistEditor::open(
                            SmartEdit::Rules {
                                playlist: playlist.clone(),
                            },
                            window,
                            cx,
                        );
                    }
                })
        });
    let actions = match playlist.owned {
        true => visibility
            .into_iter()
            .chain([MenuItem::new("edit-playlist", t!("playlist-edit-title"))
                .icon("icons/pencil.svg")
                .on_click({
                    let playlist = playlist.clone();
                    move |_, window, cx| {
                        PlaylistEditor::open(Edit::Details(playlist.clone()), window, cx);
                    }
                })])
            .chain(smart_rules)
            .chain(menus.merge_item(&playlist, cx))
            .chain([
                MenuItem::new("delete-playlist", t!("playlist-delete-title"))
                    .icon("icons/trash-2.svg")
                    .on_click({
                        let playlist = playlist.clone();
                        move |_, window, cx| {
                            PlaylistEditor::open(Edit::Delete(playlist.clone()), window, cx);
                        }
                    }),
            ])
            .chain([export_item(playlist, cx)])
            .collect(),
        false => Vec::new(),
    };

    sections(
        item_shell("playlist-context-menu", tiles),
        vec![
            open_item(Destination::Playlist(id.into()), "menu-go-to-playlist", cx),
            collection_queue_items(from, playback),
            actions,
            match imported {
                true => Vec::new(),
                false => vec![copy_link_item(
                    "copy-playlist-link",
                    MediaKind::Playlist,
                    Some(&copied),
                    cx,
                )],
            },
        ],
    )
}

/// The entry that writes the files of an owned playlist to disk. It is disabled unless the
/// playlist is known to hold one, since the file would come out empty.
fn export_item(playlist: Playlist, cx: &App) -> MenuItem {
    let files = Maple::global(cx)
        .library
        .read(cx)
        .holds_any(&playlist.id, Shelf::Local)
        == Some(true);
    let item = MenuItem::new("export-playlist", t!("menu-export-playlist"))
        .icon("icons/square-arrow-out-up-right.svg");
    match files {
        true => item.on_click(move |_, _, cx| local::export_playlist(playlist.clone(), cx)),
        false => item.disabled(),
    }
}

/// The menu of the liked songs: their page unless it is open already, the queue and the pin.
pub(crate) fn liked_menu(playback: Entity<Playback>, cx: &App) -> Menu {
    let pin = Pin::liked();
    let from = Origin::saved().named(pin.label());

    sections(
        Menu::new("liked-context-menu").min_w(ITEM_MENU_WIDTH),
        vec![
            open_item(Destination::from(&pin), "menu-go-to-playlist", cx),
            collection_queue_items(from, playback),
            vec![pin_action(&pin, cx)],
        ],
    )
}

pub(crate) fn item_menu(
    pin: &Pin,
    tracks: &ItemMenu,
    playback: Entity<Playback>,
    cx: &App,
) -> Menu {
    let library = Maple::global(cx).library.clone();
    let built = match pin.kind {
        PinKind::Album => library
            .read(cx)
            .album(&pin.id)
            .cloned()
            .map(|album| album_menu(album, playback.clone(), tracks, cx)),
        PinKind::Playlist => library
            .read(cx)
            .playlist(&pin.id)
            .cloned()
            .map(|playlist| playlist_menu(playlist, playback.clone(), tracks, cx)),
        PinKind::Artist => Some(artist_menu(
            library
                .read(cx)
                .artist(&pin.id)
                .cloned()
                .unwrap_or_else(|| pinned_artist(pin)),
            playback.clone(),
            false,
            cx,
        )),
        PinKind::Song => saved_track(&pin.id, cx).map(|track| tracks.for_track(&track, cx)),
        PinKind::Liked => Some(liked_menu(playback.clone(), cx)),
    };

    built.unwrap_or_else(|| sparse_menu(pin, playback, cx))
}

pub(crate) fn pinned_artist(pin: &Pin) -> SavedArtist {
    SavedArtist {
        id: pin.id.clone(),
        name: pin.title.clone(),
        cover: pin.cover.clone(),
        ..Default::default()
    }
}

fn sparse_menu(pin: &Pin, playback: Entity<Playback>, cx: &App) -> Menu {
    let destination = Destination::from(pin);
    let copied = pin.id.clone();
    let kind = media_kind(pin.kind);
    let open = MenuItem::new("open-pin", i18n::lookup(open_key(pin.kind), None))
        .icon("icons/info.svg")
        .on_click(move |_, _, cx| navigate(destination.clone(), cx));

    sections(
        Menu::new("pin-context-menu").min_w(ITEM_MENU_WIDTH),
        vec![
            vec![open],
            transport_items(pin, playback),
            vec![copy_link_item("copy-pin-link", kind, Some(&copied), cx)],
            vec![pin_action(pin, cx)],
        ],
    )
}

/// The Fluent key of the entry that opens a pin's page, worded the way the kind's full menu
/// words it.
fn open_key(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Album => "menu-go-to-album",
        PinKind::Playlist => "menu-go-to-playlist",
        PinKind::Artist => "menu-go-to-artist",
        PinKind::Song => "menu-view-details",
        PinKind::Liked => "menu-go-to-playlist",
    }
}

/// The three queue placements share both their labels and their loading path.
fn collection_queue_items(origin: Origin, playback: Entity<Playback>) -> Vec<MenuItem> {
    [
        (
            "play-collection-next",
            "menu-play-next",
            "icons/list-start.svg",
            QueuePlacement::Next,
        ),
        (
            "enqueue-collection",
            "menu-add-to-queue",
            "icons/list-plus.svg",
            QueuePlacement::End,
        ),
        (
            "play-collection-last",
            "menu-play-last",
            "icons/list-end.svg",
            QueuePlacement::Last,
        ),
    ]
    .into_iter()
    .map(|(id, label, icon, placement)| {
        let origin = origin.clone();
        let playback = playback.clone();
        let mut args = i18n::FluentArgs::new();
        args.set("count", 1);
        MenuItem::new(id, i18n::lookup(label, Some(&args)))
            .icon(icon)
            .on_click(move |_, _, cx| {
                playback.update(cx, |playback, cx| {
                    playback.enqueue_collection(origin.clone(), placement, cx)
                });
            })
    })
    .collect()
}

fn transport_items(pin: &Pin, playback: Entity<Playback>) -> Vec<MenuItem> {
    let played = Origin::from(pin);
    let mut items = match pin.kind {
        PinKind::Song | PinKind::Artist => {
            let playing = playback.clone();
            let origin = played.clone();
            let (label, icon) = match pin.kind {
                PinKind::Song => ("menu-song-radio", "icons/radio.svg"),
                _ => ("menu-play-artist", "icons/play.svg"),
            };
            vec![
                MenuItem::new("play-pin", i18n::lookup(label, None))
                    .icon(icon)
                    .on_click(move |_, _, cx| {
                        playing.update(cx, |playback, cx| playback.play_origin(origin.clone(), cx));
                    }),
            ]
        }
        _ => Vec::new(),
    };
    if pin.kind != PinKind::Song {
        items.extend(collection_queue_items(played, playback));
    }
    items
}

/// Pins or unpins anything the app can open. Every context menu carries it, and the provider
/// that keeps pins of its own is told alongside the local list.
pub(crate) fn pin_action(pin: &Pin, cx: &App) -> MenuItem {
    let pins = Maple::global(cx).pins.clone();
    let session = Maple::global(cx).session.clone();
    let known = session.read(cx).slug_for(&pin.id).is_some();
    let pinned = pins.read(cx).holds(pin, cx);
    let held = pin.clone();

    let item = MenuItem::new(
        "pin",
        i18n::lookup(if pinned { "nav-unpin" } else { "nav-pin" }, None),
    )
    .icon("icons/pin.svg");
    match known {
        false => item.disabled(),
        true => item.on_click(move |_, _, cx| {
            pins.update(cx, |pins, cx| pins.toggle(held.clone(), cx));
        }),
    }
}

fn media_kind(kind: PinKind) -> MediaKind {
    match kind {
        PinKind::Album => MediaKind::Album,
        PinKind::Artist => MediaKind::Artist,
        PinKind::Playlist => MediaKind::Playlist,
        PinKind::Song => MediaKind::Track,
        PinKind::Liked => MediaKind::Playlist,
    }
}

pub(crate) fn saved_track(id: &str, cx: &App) -> Option<Track> {
    Maple::global(cx)
        .library
        .read(cx)
        .state(Shelf::of(id))
        .tracks()
        .iter()
        .find(|track| track.id.as_deref() == Some(id))
        .cloned()
}

/// The Copy link item. The link is made while the menu is built, so an item with no link shows
/// up disabled and says why on hover.
fn copy_link_item(id: &'static str, kind: MediaKind, target: Option<&str>, cx: &App) -> MenuItem {
    let item = MenuItem::new(id, t!("menu-copy-link")).icon("icons/link.svg");
    match share_link(kind, target, cx) {
        Ok(url) => item.on_click(move |_, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
            Toasts::show(Outcome::Done, "toast-link-copied", cx);
        }),
        Err(reason) => item.disabled().tooltip(reason),
    }
}

/// The link that shares `id`, or the Fluent key of the reason there is none.
fn share_link(kind: MediaKind, id: Option<&str>, cx: &App) -> Result<String, &'static str> {
    let Some(id) = id else {
        return Err("menu-copy-link-none");
    };
    let local = music::is_local_id(id);
    let session = Maple::global(cx).session.read(cx);
    let client = match local {
        true => session.local_client(),
        false => session.client(),
    };
    client
        .and_then(|client| client.share_url(kind, id))
        .ok_or(match local {
            true => "menu-copy-link-local",
            false => "menu-copy-link-none",
        })
}

/// The menu behind the playlists of the library page, which creates a playlist on `shelf`,
/// a smart one where its provider takes them, or imports an M3U file into the local shelf.
pub(crate) fn new_playlist_menu(
    shelf: Shelf,
    on_create: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Menu {
    // A provider with smart playlists offers a rules-first playlist next to the plain one.
    let smart = !shelf.local()
        && Maple::global(cx)
            .session
            .read(cx)
            .capabilities_of(shelf)
            .smart_playlists;
    Menu::new("playlist-background-menu")
        .item(
            MenuItem::new("create-playlist", t!("menu-new-playlist"))
                .icon("icons/plus.svg")
                .on_click(on_create),
        )
        .items(smart.then(|| {
            MenuItem::new("create-smart-playlist", t!("smart-rules-create-title"))
                .icon("icons/list-plus.svg")
                .on_click(move |_, window, cx| {
                    SmartPlaylistEditor::open(SmartEdit::Create { shelf }, window, cx);
                })
        }))
        .item(
            MenuItem::new("import-playlist", t!("menu-import-playlist"))
                .icon("icons/file-music.svg")
                .on_click(|_, _, cx| local::import_playlist(cx)),
        )
}

/// The whole album or playlist a download tile acts on.
enum Saved {
    Album(Album),
    Playlist(Playlist),
}

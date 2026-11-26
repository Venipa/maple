use gpui::App;
use i18n::t;
use music::{ArtistRef, SavedArtist};
use state::{Maple, Shelf};
use ui::Button;

use crate::shared::cells;

/// Whether `artist_id` names an artist the account can subscribe to: the provider follows
/// artists, the session is signed in and the artist is not one of the local files.
pub(crate) fn subscribable(artist_id: &str, cx: &App) -> bool {
    let session = Maple::global(cx).session.read(cx);
    session.capabilities().follow_artists && !session.guest() && !music::is_local_id(artist_id)
}

/// The Subscribe pill for `artist`, reading Subscribed once the account follows it. It is the
/// same switch as the Favorites heart, since a subscription is how the provider favorites an
/// artist. `count` is the artist's subscriber count, shown in the pill when given. None where
/// the artist cannot be subscribed to.
pub(crate) fn subscribe_button(
    key: impl Into<gpui::ElementId>,
    artist: SavedArtist,
    count: Option<u64>,
    cx: &App,
) -> Option<Button> {
    if !subscribable(&artist.id, cx) {
        return None;
    }
    let library = Maple::global(cx).library.clone();
    let saved = library.read(cx).saved_artist(&artist.id);
    let value = count.map(cells::count);
    let label = match (saved, &value) {
        (false, None) => t!("artist-subscribe"),
        (true, None) => t!("artist-subscribed"),
        (false, Some(value)) => t!("artist-subscribe-count", value = value),
        (true, Some(value)) => t!("artist-subscribed-count", value = value),
    };
    let button = Button::new(key.into())
        .icon(match saved {
            true => "icons/user-check.svg",
            false => "icons/user-plus.svg",
        })
        .label(label)
        .disabled(library.read(cx).pending_artist(&artist.id));
    Some(
        match saved {
            true => button.secondary(),
            false => button.outline(),
        }
        .on_click(move |_, _, cx| {
            // A pill inside a pressable row must not open the row as well.
            cx.stop_propagation();
            // Over a catalog the pill only unsubscribes, so it is the way back and needs no toast.
            library.update(cx, |library, cx| {
                match saved && !library.shape(Shelf::of(&artist.id)).is_catalog() {
                    true => library.toggle_artist(artist.clone(), cx),
                    false => library.heart_artist(artist.clone(), cx),
                }
            });
        }),
    )
}

/// The Subscribe pill for the one artist credited on an album or song page, after the artist's
/// name. None when several artists are credited, the credit is a plain channel, or the artist
/// cannot be subscribed to.
pub(crate) fn credited(key: &'static str, refs: &[ArtistRef], cx: &App) -> Option<Button> {
    let [credit] = refs else {
        return None;
    };
    let id = credit.id.clone().filter(|_| !credit.channel)?;
    let artist = Maple::global(cx)
        .library
        .read(cx)
        .artist(&id)
        .cloned()
        .unwrap_or_else(|| SavedArtist {
            id,
            name: credit.name.clone(),
            ..Default::default()
        });
    subscribe_button(key, artist, None, cx).map(Button::small)
}

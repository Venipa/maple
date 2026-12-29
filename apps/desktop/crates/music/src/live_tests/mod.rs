mod add_album;
mod follow_artist;
mod playlist_cover;
mod playlist_ownership;
mod playlist_privacy;
mod release_type;

use storage::Database;

use crate::ledger::Ledger;
use crate::youtube::YouTubeProvider;

/// The provider with the accounts of the app, and a database of its own for files in playlists.
fn youtube() -> YouTubeProvider {
    let database = Database::at(std::env::temp_dir().join("maple-live-tests.sqlite"));
    YouTubeProvider::new(Ledger::new(database))
}

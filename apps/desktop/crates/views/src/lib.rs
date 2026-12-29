mod chrome;
mod layers;
mod root;
mod screens;
pub mod setup;
mod shared;
mod shells;

pub use chrome::ToastStack;
#[cfg(target_os = "macos")]
pub use chrome::traffic_lights;
pub use root::Root;
use screens::artist::ArtistView;
use screens::detail::DetailView;
use screens::equalizer::EqualizerView;
use screens::genre::GenreView;
use screens::history::HistoryView;
use screens::home::HomeView;
pub use screens::library::LibraryView;
pub use screens::login::LoginView;
pub use screens::settings::SettingsView;
use screens::song::SongView;
use screens::user::UserView;
use shared::adaptive::Adaptive;

/// Opens the expanded player on the tab it last showed, for a file opened from a file manager.
pub fn open_player(cx: &mut gpui::App) {
    chrome::Expanded::open(cx);
}

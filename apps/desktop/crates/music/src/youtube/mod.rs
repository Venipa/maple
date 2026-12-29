mod accounts;
mod auth;
mod client;
mod explore;
mod genres;
mod links;
mod lyrics;
mod playback;
mod radio;
mod segments;
mod subscriptions;
mod uploads;
mod wire;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, SystemTime};

use anyhow::{Context as _, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use ytmusic::YtMusic;

use crate::book::{Book, Entry};
use crate::ledger::Ledger;
use crate::youtube::playback::Factory;

use crate::{
    AccountChoices, AccountKind, Arrival, Capabilities, InputSource, MusicProvider,
    PlaybackFactory, PromptSink, ProviderSession, Shape, SignIn, SignInFailure, SignInProblem,
    SignInPrompt, StoredAccount, UserProfile, WebSignIn, credentials,
};
pub use client::YouTubeClient;
pub use lyrics::YouTubeLyrics;

const GUEST_ID: &str = "youtube-guest";
/// Google's sign-in page, told to come back to YouTube Music once the account is in: the same url
/// YouTube Music's own Sign in button opens, `www.youtube.com/signin` hop included, so that the
/// second load the sign-in window falls back on runs exactly what that button would.
const SIGN_IN_URL: &str = "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&passive=true&continue=https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue%26next%3Dhttps%253A%252F%252Fmusic.youtube.com%252F";
const LANDING: &str = "music.youtube.com";
const COOKIE_DOMAIN: &str = "youtube.com";
/// How often a signed-in session asks Google for fresh cookies, the cadence of an open YouTube tab.
const ROTATION: Duration = Duration::from_secs(10 * 60);
/// How often the rotation loop looks at the wall clock. A machine that slept past a rotation
/// catches up within this, since a monotonic timer stops while the system is suspended.
const ROTATION_CHECK: Duration = Duration::from_secs(60);

/// The file the stored accounts live in, inside the provider's accounts folder.
const BOOK: &str = "accounts.json";

/// What opens one stored account: the cookie header it signed in with and which of the
/// browser's signed-in Google accounts it is. The brand page, if any, is the entry's channel.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Login {
    cookies: String,
    authuser: usize,
}

type Accounts = Book<Login>;

/// How long a track waits on a minting page that is already attested. Minting there takes
/// milliseconds and the rest is the app's polling, so a track usually starts on a real token.
const WARM_WAIT: Duration = Duration::from_secs(2);
/// How often a track waiting on a warm page looks for its token.
const WARM_POLL: Duration = Duration::from_millis(50);

/// Asks the app for the proof-of-origin token the client needs. Every answer comes out of
/// `music::potoken`. The client waits up to [`WARM_WAIT`] when the app has an attested page open,
/// and never on a page that still has to load.
struct Minter;

#[async_trait]
impl ytmusic::Minter for Minter {
    async fn mint(&self, binding: &str) -> Option<String> {
        if let Some(token) = crate::potoken::token(binding) {
            return Some(token);
        }
        if !crate::potoken::warm() {
            return None;
        }
        let deadline = std::time::Instant::now() + WARM_WAIT;
        while std::time::Instant::now() < deadline {
            tokio::time::sleep(WARM_POLL).await;
            if let Some(token) = crate::potoken::minted(binding) {
                return Some(token);
            }
        }
        None
    }
}

pub struct YouTubeProvider {
    /// `accounts.json`: every stored account and which one is active, or that a guest is.
    file: PathBuf,
    /// The folder of the per-account cookie stores ytmusic writes back to as Google rotates
    /// each session. An account's pasted header seeds its store when the store is missing.
    stores: PathBuf,
    /// The stored accounts as last read or written, so listing them never touches the disk.
    book: Mutex<Accounts>,
    resolved: PathBuf,
    player: PathBuf,
    ledger: Ledger,
}

impl YouTubeProvider {
    pub fn new(ledger: Ledger) -> Self {
        let account = credentials::dir("youtube");
        let cache = credentials::root().join("youtube");
        let file = account.join(BOOK);
        Self {
            book: Mutex::new(read_book(&file)),
            file,
            stores: account.join("cookies"),
            resolved: cache.join("resolved.json"),
            player: cache.join("player.json"),
            ledger,
        }
    }

    fn book(&self) -> MutexGuard<'_, Accounts> {
        self.book
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Changes the stored accounts and writes them back. The change stays in memory even when
    /// the write fails, so the running app goes on with what the user did.
    fn edit<R>(&self, change: impl FnOnce(&mut Accounts) -> R) -> Result<R> {
        let mut book = self.book();
        let changed = change(&mut book);
        let body = serde_json::to_vec_pretty(&*book).context("cannot encode youtube accounts")?;
        credentials::write(&self.file, &body).context("cannot store youtube accounts")?;
        Ok(changed)
    }

    /// The active account's id, brand page and login, if one is active.
    fn active(&self) -> Option<(String, Option<String>, Login)> {
        let book = self.book();
        let entry = book.active()?;
        Some((entry.id.clone(), entry.channel.clone(), entry.data.clone()))
    }

    /// Where the account `id` keeps its rotating cookies. The id is hashed into the name, since
    /// an email or channel name is no safe file name.
    fn store_of(&self, id: &str) -> PathBuf {
        use md5::{Digest as _, Md5};
        let digest = Md5::digest(id.as_bytes());
        let name: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        self.stores.join(format!("{name}.json"))
    }

    fn login_client(&self, id: &str, page_id: Option<&str>, login: &Login) -> Arc<YtMusic> {
        self.cookie_client(&login.cookies, login.authuser, page_id, self.store_of(id))
    }

    fn cookie_client(
        &self,
        cookies: &str,
        authuser: usize,
        page_id: Option<&str>,
        store: PathBuf,
    ) -> Arc<YtMusic> {
        let api = YtMusic::with_cookies(cookies).as_user(authuser);
        let api = match page_id {
            Some(page) => api.as_page(page),
            None => api,
        };
        Arc::new(
            api.persist_cookies(store)
                .cache_resolutions(self.resolved.clone())
                .cache_player(self.player.clone())
                .mint_po_tokens(Arc::new(Minter)),
        )
    }

    fn guest_client(&self) -> Arc<YtMusic> {
        Arc::new(
            YtMusic::anonymous()
                .cache_player(self.player.clone())
                .mint_po_tokens(Arc::new(Minter)),
        )
    }

    /// A signed-in session over `api`. It starts the loop that keeps the cookies rotated, so it
    /// must be called on the tokio runtime.
    fn authenticated_session(
        &self,
        api: Arc<YtMusic>,
        profile: UserProfile,
        store: &Path,
    ) -> ProviderSession {
        let since = rotated_at(store).unwrap_or_else(SystemTime::now);
        keep_fresh(Arc::downgrade(&api), since);
        let client = YouTubeClient::new(api.clone())
            .owned_by(profile.display_name.clone())
            .with_files(self.ledger.clone(), profile.id.clone());
        ProviderSession {
            profile,
            api: Arc::new(client),
            playback: Arc::new(Factory::new(api)),
            shape: Shape::Saved,
            authenticated: true,
            // Liked music carries no dates, but it lists the latest like first. Your own
            // playlists carry none either, and add a song at the bottom unless set otherwise.
            capabilities: Capabilities {
                playcounts: false,
                playlist_covers: true,
                playlist_order: true,
                file_uploads: true,
                qualities: playback::QUALITIES,
                song_arrival: Some(Arrival::NewestFirst),
                playlist_arrival: Some(Arrival::OldestFirst),
                ..Capabilities::ALL
            },
        }
    }

    fn guest_session(&self, api: Arc<YtMusic>) -> ProviderSession {
        ProviderSession {
            profile: UserProfile {
                id: GUEST_ID.to_string(),
                display_name: "YouTube Music".to_string(),
                avatar: None,
            },
            api: Arc::new(YouTubeClient::new(api.clone())),
            playback: Arc::new(Factory::new(api)),
            shape: Shape::Saved,
            authenticated: false,
            capabilities: Capabilities {
                playcounts: false,
                // a guest has no account to keep a rating in
                dislike: false,
                qualities: playback::QUALITIES,
                song_arrival: Some(Arrival::NewestFirst),
                ..Capabilities::ALL
            },
        }
    }

    async fn connect(
        &self,
        cookies: &str,
        prompt: &PromptSink,
        input: &mut InputSource,
    ) -> Result<ProviderSession> {
        let cookies = auth::header(cookies)?;

        let found = accounts::list(&cookies).await;
        let account = match found.len() {
            0 => anyhow::bail!("cookies were not accepted; sign in to the browser first"),
            1 => &found[0],
            _ => pick(&found, prompt, input).await?,
        };
        // A new header starts a new cookie store rather than one rotated from older cookies.
        credentials::remove(&self.store_of(&account.identity.key()));
        self.add(account, cookies)
    }

    /// Lists the channels the active account's cookies reach and adds the one the user picks
    /// as an account of its own, its cookie store starting from the active one's rotated cookies.
    async fn switch_channel(
        &self,
        prompt: &PromptSink,
        input: &mut InputSource,
    ) -> Result<ProviderSession> {
        let (id, _, login) = self.active().context("no account is signed in")?;
        let found = accounts::list(&login.cookies).await;
        if found.is_empty() {
            anyhow::bail!("the account's cookies were not accepted; sign in again");
        }
        let account = pick(&found, prompt, input).await?;
        let store = self.store_of(&account.identity.key());
        if !store.exists()
            && let Ok(rotated) = std::fs::read(self.store_of(&id))
            && let Err(error) = credentials::write(&store, &rotated)
        {
            log::warn!("youtube: cannot copy the cookie store to the new channel: {error:#}");
        }
        self.add(account, login.cookies)
    }

    /// Stores `account`, signed in with `cookies`, as the active account and opens it. It must
    /// be called on the tokio runtime.
    fn add(&self, account: &accounts::Account, cookies: String) -> Result<ProviderSession> {
        let id = account.identity.key();
        let page_id = account.identity.page_id.clone();
        let mut profile = wire::profile(account.identity.profile.clone());
        profile.id = id.clone();
        let login = Login {
            cookies,
            authuser: account.index,
        };
        let api = self.login_client(&id, page_id.as_deref(), &login);
        self.edit(|book| {
            book.add(Entry {
                id: id.clone(),
                name: profile.display_name.clone(),
                detail: account.identity.profile.email.clone(),
                avatar: profile.avatar.clone(),
                channel: page_id.clone(),
                premium: None,
                data: login,
            })
        })?;
        log::debug!(
            "youtube: cookie sign-in succeeded for authuser {} page {page_id:?}",
            account.index
        );
        Ok(self.authenticated_session(api, profile, &self.store_of(&id)))
    }

    /// The session the stored cookies still hold, or nothing when YouTube refused them. Every
    /// other failure, an unreachable host, a 5xx or a page that is not the API, is handed back
    /// instead, so a bad moment at boot never reads as an account that went bad.
    async fn restore_cookies(
        &self,
        id: &str,
        page_id: Option<&str>,
        login: &Login,
    ) -> Result<Option<ProviderSession>> {
        let authuser = login.authuser;
        let store = self.store_of(id);
        let api = self.login_client(id, page_id, login);
        let fresh = rotated_at(&store)
            .is_some_and(|at| at.elapsed().is_ok_and(|elapsed| elapsed < ROTATION));
        if !fresh && let Err(error) = api.rotate_cookies().await {
            log::warn!("youtube: cannot rotate the stored cookies: {error:#}");
        }
        match api.restore_profile(id).await {
            Ok(profile) => {
                log::debug!(
                    "youtube: restored the session for authuser {authuser} page {page_id:?}"
                );
                let mut profile = wire::profile(profile);
                profile.id = id.to_owned();
                // the account page shows the name and picture YouTube answers with now
                self.edit(|book| book.refresh(id, &profile.display_name, profile.avatar.clone()))
                    .unwrap_or_else(|error| log::warn!("youtube: {error:#}"));
                Ok(Some(self.authenticated_session(api, profile, &store)))
            }
            Err(error) if error.is::<ytmusic::SignedOut>() => {
                log::warn!("youtube: the cached cookies are no longer usable: {error:#}");
                Ok(None)
            }
            Err(error) if error.is::<ytmusic::NetworkBlocked>() => {
                Err(error.context(SignInFailure(SignInProblem::Blocked)))
            }
            Err(error) => Err(error),
        }
    }

    /// Records that the user chose to listen as a guest, so the next launch restores that
    /// instead of asking again. The stored accounts stay for the account page.
    fn store_guest(&self) {
        if let Err(error) = self.edit(Accounts::go_guest) {
            log::warn!("youtube: cannot remember the guest session: {error:#}");
        }
    }
}

/// When a cookie store was last written, which is when Google last rotated its session.
/// Nothing when there is no store yet, as after a fresh sign-in.
fn rotated_at(store: &Path) -> Option<SystemTime> {
    std::fs::metadata(store)
        .and_then(|meta| meta.modified())
        .ok()
}

/// The stored accounts, or none when the file is missing or unreadable.
fn read_book(file: &Path) -> Accounts {
    let Ok(body) = std::fs::read(file) else {
        return Accounts::default();
    };
    serde_json::from_slice(&body).unwrap_or_else(|error| {
        log::warn!("youtube: cannot read the stored accounts: {error}");
        Accounts::default()
    })
}

/// Rotates the session cookies every `ROTATION` of wall-clock time, counted from `since`, for as
/// long as the client lives, the way an open YouTube tab does. The loop ends once the session
/// drops the client.
fn keep_fresh(api: Weak<YtMusic>, since: SystemTime) {
    tokio::spawn(async move {
        let mut rotated = since;
        loop {
            tokio::time::sleep(ROTATION_CHECK).await;
            let Some(api) = api.upgrade() else {
                return;
            };
            if rotated.elapsed().is_ok_and(|elapsed| elapsed < ROTATION) {
                continue;
            }
            match api.rotate_cookies().await {
                Ok(()) => log::debug!("youtube: rotated the session cookies"),
                Err(error) => log::warn!("youtube: cannot rotate the session cookies: {error:#}"),
            }
            rotated = SystemTime::now();
        }
    });
}

async fn pick<'a>(
    found: &'a [accounts::Account],
    prompt: &PromptSink,
    input: &mut InputSource,
) -> Result<&'a accounts::Account> {
    prompt(SignInPrompt::Accounts(AccountChoices {
        kind: AccountKind::Session,
        accounts: found.iter().map(accounts::Account::choice).collect(),
    }));
    let picked = input.recv().await.context("sign-in was cancelled")?;
    found
        .iter()
        .find(|account| account.id() == picked.trim())
        .context("that account is no longer signed in")
}

#[async_trait]
impl MusicProvider for YouTubeProvider {
    fn name(&self) -> &'static str {
        "YouTube Music"
    }

    fn slug(&self) -> &'static str {
        "youtube"
    }

    fn link(&self, link: &str) -> Option<crate::link::Linked> {
        links::read(link)
    }

    fn reach(&self) -> Option<String> {
        Some("music.youtube.com".to_owned())
    }

    fn public_art(&self) -> bool {
        true
    }

    fn sign_in_options(&self) -> Vec<SignIn> {
        vec![SignIn::Anonymous, SignIn::Secret]
    }

    fn stored(&self) -> bool {
        let book = self.book();
        book.active().is_some() || book.guest()
    }

    fn stored_guest(&self) -> bool {
        self.book().guest()
    }

    fn offline_playback(&self) -> Option<Arc<dyn PlaybackFactory>> {
        let api = match self.active() {
            Some((id, page_id, login)) => self.login_client(&id, page_id.as_deref(), &login),
            None if self.stored_guest() => self.guest_client(),
            None => return None,
        };
        Some(Arc::new(Factory::new(api)))
    }

    async fn restore(&self) -> Result<Option<ProviderSession>> {
        if let Some((id, page_id, login)) = self.active() {
            return self.restore_cookies(&id, page_id.as_deref(), &login).await;
        }
        if self.stored_guest() {
            log::debug!("youtube: restoring guest session");
            return Ok(Some(self.guest_session(self.guest_client())));
        }
        Ok(None)
    }

    async fn sign_in(
        &self,
        method: SignIn,
        prompt: crate::PromptSink,
        mut input: InputSource,
    ) -> Result<ProviderSession> {
        match method {
            SignIn::Anonymous | SignIn::Default => {
                self.store_guest();
                Ok(self.guest_session(self.guest_client()))
            }
            SignIn::Secret => {
                prompt(SignInPrompt::Secret);
                let cookies = input.recv().await.context("sign-in was cancelled")?;
                self.connect(&cookies, &prompt, &mut input).await
            }
            SignIn::Channel => self.switch_channel(&prompt, &mut input).await,
            SignIn::Path(_) => Err(anyhow::anyhow!(
                "youtube does not sign in with a folder path"
            )),
        }
    }

    fn sign_out(&self) {
        if let Some((id, _, _)) = self.active() {
            self.remove_account(&id);
        }
    }

    fn accounts(&self) -> Vec<StoredAccount> {
        self.book().listed()
    }

    fn use_account(&self, id: &str) -> bool {
        self.edit(|book| book.switch(id)).unwrap_or_else(|error| {
            log::warn!("youtube: {error:#}");
            false
        })
    }

    fn remove_account(&self, id: &str) {
        match self.edit(|book| book.remove(id)) {
            Ok(Some(_)) => credentials::remove(&self.store_of(id)),
            Ok(None) => {}
            Err(error) => log::warn!("youtube: {error:#}"),
        }
    }

    fn remember_premium(&self, id: &str, premium: bool) {
        if let Err(error) = self.edit(|book| book.set_premium(id, premium)) {
            log::warn!("youtube: {error:#}");
        }
    }

    fn web_sign_in(&self) -> Option<WebSignIn> {
        Some(WebSignIn {
            url: SIGN_IN_URL,
            landing: LANDING,
            domain: COOKIE_DOMAIN,
            proof: auth::PROOF,
            agent: None,
        })
    }
}

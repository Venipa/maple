//! One client's WebSocket: requests read in order and handed to the hub, replies written by a
//! task of their own so a slow client never holds the hub's lock.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{Message, WebSocket};
use futures_util::{SinkExt as _, StreamExt as _};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::hub::{self, Hub, Place};
use crate::protocol::{Playback, Reason, Reply, Request, VERSION};

/// How many replies wait for a client before newer ones are dropped.
const BACKLOG: usize = 64;
/// How long a client may stay silent before the server hangs up. Maple pings well within it.
const IDLE: Duration = Duration::from_secs(60);
/// The longest display name kept, in characters.
const NAME: usize = 64;
/// The longest provider slug accepted, in bytes.
const SLUG: usize = 32;
/// The longest picture address accepted, in bytes.
const IMAGE: usize = 2048;
/// The hosts a picture may come from: where YouTube and Google keep account pictures and
/// covers. Every member loads it, so any other host would learn their addresses.
const IMAGE_HOSTS: [&str; 3] = [".googleusercontent.com", ".ggpht.com", ".ytimg.com"];
/// How many messages a client may send per second on average, and in one burst.
const RATE: f64 = 10.0;
const BURST: f64 = 30.0;

/// A token bucket bounding how fast one connection's messages are handled.
struct Bucket {
    tokens: f64,
    last: Instant,
}

impl Bucket {
    fn new(now: Instant) -> Self {
        Self {
            tokens: BURST,
            last: now,
        }
    }

    /// Whether a message arriving at `now` may be handled.
    fn take(&mut self, now: Instant) -> bool {
        let earned = now.saturating_duration_since(self.last).as_secs_f64() * RATE;
        self.tokens = (self.tokens + earned).min(BURST);
        self.last = now;
        let allowed = self.tokens >= 1.0;
        if allowed {
            self.tokens -= 1.0;
        }
        allowed
    }
}

/// Serves one client until it hangs up or goes quiet, then takes it out of its session.
pub async fn serve(socket: WebSocket, hub: Arc<Hub>, from: IpAddr) {
    let (mut sink, mut stream) = socket.split();
    let (outbox, mut replies) = mpsc::channel::<Arc<str>>(BACKLOG);
    let writer = tokio::spawn(async move {
        while let Some(text) = replies.recv().await {
            if sink
                .send(Message::Text(text.as_ref().into()))
                .await
                .is_err()
            {
                break;
            }
        }
        sink.close().await.ok();
    });

    let mut place: Option<Place> = None;
    let mut bucket = Bucket::new(Instant::now());
    while let Ok(Some(Ok(message))) = tokio::time::timeout(IDLE, stream.next()).await {
        let text = match message {
            Message::Text(text) => text,
            Message::Close(_) => break,
            Message::Binary(_) | Message::Ping(_) | Message::Pong(_) => continue,
        };
        // a client flooding the server loses what it sends past the limit, unread
        if !bucket.take(Instant::now()) {
            tracing::debug!("a client is sending too fast, a message was dropped");
            continue;
        }
        let request = match serde_json::from_str::<Request>(&text) {
            Ok(request) => request,
            Err(error) => {
                tracing::debug!("unreadable request: {error}");
                refuse(&outbox, Reason::Invalid, None);
                continue;
            }
        };
        match request {
            Request::Create {
                version,
                name,
                image,
                provider,
            } => {
                if version != VERSION {
                    refuse(&outbox, Reason::Version, None);
                    continue;
                }
                if let Some(old) = place.take() {
                    hub.leave(&old, true);
                }
                let Some(provider) = slug(provider) else {
                    refuse(&outbox, Reason::Invalid, None);
                    continue;
                };
                match hub.create(
                    display(name),
                    picture(image),
                    provider,
                    from,
                    outbox.clone(),
                ) {
                    Ok(joined) => place = Some(joined),
                    Err(reason) => refuse(&outbox, reason, None),
                }
            }
            Request::Join {
                version,
                code,
                name,
                image,
                providers,
            } => {
                if version != VERSION {
                    refuse(&outbox, Reason::Version, None);
                    continue;
                }
                if let Some(old) = place.take() {
                    hub.leave(&old, true);
                }
                let code: String = code.chars().filter(char::is_ascii_digit).collect();
                match hub.join(
                    &code,
                    display(name),
                    picture(image),
                    &providers,
                    from,
                    outbox.clone(),
                ) {
                    Ok(joined) => place = Some(joined),
                    Err((reason, provider)) => refuse(&outbox, reason, provider),
                }
            }
            Request::State { state, seq } => match &place {
                Some(place) => hub.share(place, cleaned(state), seq),
                None => refuse(&outbox, Reason::Invalid, None),
            },
            Request::Leave => {
                if let Some(old) = place.take() {
                    hub.leave(&old, true);
                }
            }
            Request::Kick { member } => match &place {
                Some(place) => hub.kick(place, &member),
                None => refuse(&outbox, Reason::Invalid, None),
            },
            Request::Ping { t } => hub::send(&outbox, &Reply::Pong { t, now: hub::now() }),
        }
    }

    if let Some(place) = place.take() {
        hub.leave(&place, false);
    }
    drop(outbox);
    writer.abort();
}

fn refuse(outbox: &hub::Outbox, reason: Reason, provider: Option<String>) {
    hub::send(outbox, &Reply::Error { reason, provider });
}

/// A display name as shown to the others: trimmed, cut short, and never empty.
fn display(name: String) -> String {
    let name: String = name.trim().chars().take(NAME).collect();
    match name.is_empty() {
        true => "Listener".to_owned(),
        false => name,
    }
}

/// A provider slug, when it reads as one.
fn slug(provider: String) -> Option<String> {
    let valid = !provider.is_empty()
        && provider.len() <= SLUG
        && provider
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    valid.then_some(provider)
}

/// A picture address, when it is a short https one on one of `IMAGE_HOSTS`. Anything else is
/// dropped, since every member loads it.
fn picture(image: Option<String>) -> Option<String> {
    image.filter(|image| allowed(image))
}

/// A shared state whose tracks keep a cover, or the picture of whoever added them, only when
/// `picture` would keep it, since every member loads those too.
fn cleaned(mut state: Playback) -> Playback {
    for track in state.track.iter_mut().chain(&mut state.upcoming) {
        clean(track.get_mut("cover"));
        clean(
            track
                .get_mut("added_by")
                .and_then(|by| by.get_mut("avatar")),
        );
    }
    state
}

/// Clears a picture address in a track unless it is one `picture` would keep.
fn clean(image: Option<&mut Value>) {
    let Some(image) = image else {
        return;
    };
    if !image.as_str().is_some_and(allowed) {
        *image = Value::Null;
    }
}

/// Whether `image` is a short https address on one of `IMAGE_HOSTS`.
fn allowed(image: &str) -> bool {
    let host = image
        .strip_prefix("https://")
        .and_then(|rest| rest.split(['/', '?', '#']).next())
        .unwrap_or_default();
    image.len() <= IMAGE
        && host.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'.'
        })
        && IMAGE_HOSTS
            .iter()
            .any(|domain| host.strip_suffix(domain).is_some_and(|sub| !sub.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_allows_a_burst_then_the_rate() {
        let start = Instant::now();
        let mut bucket = Bucket::new(start);
        for _ in 0..30 {
            assert!(bucket.take(start));
        }
        assert!(!bucket.take(start));
        assert!(bucket.take(start + Duration::from_millis(100)));
        assert!(!bucket.take(start + Duration::from_millis(100)));
        // a long pause refills no more than one burst
        let later = start + Duration::from_secs(60);
        assert_eq!((0..40).filter(|_| bucket.take(later)).count(), 30);
    }

    #[test]
    fn picture_keeps_only_avatar_hosts() {
        let cases = [
            ("https://lh3.googleusercontent.com/a/abc=s96-c", true),
            ("https://yt3.ggpht.com/abc=s88-c-k", true),
            ("https://i.ytimg.com/vi/abc/default.jpg", true),
            ("https://yt3.ggpht.com", true),
            ("http://yt3.ggpht.com/abc", false),
            ("https://ggpht.com/abc", false),
            ("https://evil.com/yt3.ggpht.com", false),
            ("https://yt3.ggpht.com.evil.com/abc", false),
            ("https://evilggpht.com/abc", false),
            ("https://yt3.ggpht.com:8443/abc", false),
            ("https://user@yt3.ggpht.com/abc", false),
            ("https://YT3.GGPHT.COM/abc", false),
        ];
        for (address, kept) in cases {
            assert_eq!(
                picture(Some(address.to_owned())).is_some(),
                kept,
                "{address}"
            );
        }
        let long = format!("https://yt3.ggpht.com/{}", "a".repeat(IMAGE));
        assert_eq!(picture(Some(long)), None);
    }

    #[test]
    fn a_shared_track_keeps_only_pictures_on_avatar_hosts() {
        let track = |cover: &str, avatar: &str| {
            serde_json::json!({
                "id": "abc",
                "name": "Song",
                "cover": cover,
                "added_by": { "id": "u", "name": "Someone", "avatar": avatar },
            })
        };
        let kept = "https://yt3.googleusercontent.com/abc=w544-h544";
        let state = cleaned(Playback {
            track: Some(track("https://evil.com/cover.jpg", kept)),
            upcoming: vec![
                track(kept, "https://evil.com/avatar.jpg"),
                track("file:///etc/passwd", "http://yt3.ggpht.com/abc"),
                serde_json::json!({ "id": "abc", "cover": 1, "added_by": null }),
                serde_json::json!("abc"),
            ],
            playing: true,
            position: 0,
            at: 0,
        });

        let playing = state.track.unwrap();
        assert_eq!(playing["cover"], Value::Null);
        assert_eq!(playing["added_by"]["avatar"], kept);
        assert_eq!(playing["name"], "Song");
        assert_eq!(state.upcoming[0]["cover"], kept);
        assert_eq!(state.upcoming[0]["added_by"]["avatar"], Value::Null);
        assert_eq!(state.upcoming[1]["cover"], Value::Null);
        assert_eq!(state.upcoming[1]["added_by"]["avatar"], Value::Null);
        assert_eq!(state.upcoming[2]["cover"], Value::Null);
        assert_eq!(state.upcoming[3], "abc");
    }
}

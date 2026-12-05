# Privacy Policy

Maple does not require an account and does not operate a service that stores users' music libraries, listening history, streaming credentials, or personal profiles.

## Installation count

Maple sends an optional one-time installation report to our installation counter in order to estimate how many installations of the application have occurred.

The report only contains:

- application version
- operating system

Maple does not assign an installation identifier, device identifier, streaming account identifier, listening history, music library information, or other application data in this request.

The installation report is off by default. It is sent only when the user ticks its checkbox on the sign-in screen and then starts a sign-in; cancelling sends nothing. Leaving it off does not affect Maple's functionality.

As the case with any network request, hosting and network infrastructure (Cloudflare) may process standard connection metadata such as an IP address as necessary to deliver the request. Maple does not include the IP address in the telemetry payload or use it as an application identifier.

## Update checks

Unless update checks are turned off in the settings, Maple asks GitHub's API (api.github.com) for the newest release when it starts and every 6 hours while it runs. GitHub receives the request's IP address and a user agent naming Maple's version. Downloading an update fetches it from GitHub as well.

## Sessions

When a listening session is started or joined, Maple sends the sessions server the display name and avatar URL of each member and the session's playback state: the track, the tracks queued after it, its position and whether it plays. The server keeps this in memory only, for as long as the session is open, and stores nothing on disk. Like any server it sees the connecting IP address, which it uses only to limit how many connections and sessions one address may open.

## Streaming and third-party services

When you use Spotify, Apple Music, YouTube Music, Deezer, Tidal, lyrics providers, or other online integrations, Maple communicates with those third-party services as necessary to provide the requested functionality.

Data handled by those services is subject to their respective privacy policies and terms.

## Spotify Connect

When a Spotify account is signed in, Maple shows up as a Spotify Connect device by default, so Spotify's apps can see what it plays and control it. To do this, Maple sends Spotify a device name and a device identifier.

With the default naming, the device name contains the computer's hostname, as in "Maple (my-laptop)". Every device signed in to the same Spotify account shows this name in its device list. The name can be changed to "Maple" alone or to a custom name, and Spotify Connect can be turned off, in the settings.

The device identifier is created once and kept on the device, so Spotify sees the same identifier every time Maple starts. Starting, joining or managing a Jam sends this identifier to Spotify too.

## Shared links

Opening a spotify.link or Deezer short link (link.deezer.com, deezer.page.link or dzr.page.link) makes Maple fetch that link from its host to find out where it points. The host receives the request like it would from a web browser.

## Discord rich presence

Discord rich presence is off by default. When it is turned on and Discord is running on the same computer, Maple sends Discord the title, artist and album of the playing track, a link to its cover, and when it started. Discord shows this on the user's profile. By default the status also carries a button linking to the track on its provider. The settings can hide the track details, so the status only says that music is playing.

When the track's provider has no public cover, or the track is a local file, Maple searches Deezer's public catalog for one by the track's artist and album, or its title when it has no album, and sends that cover to Discord instead. For local files this search can be turned off in the settings.

## Scrobbling

Scrobbling is off until an account is linked in the settings. Maple can scrobble to Last.fm, Libre.fm, ListenBrainz and a self-hosted Maloja server. A linked service receives the artist, title, album and length of each track played long enough to count, and when it was played. Last.fm, Libre.fm and ListenBrainz are also told which track is playing right now.

The keys and session tokens that link these accounts are stored in Maple's `settings.json`, which on Linux and macOS only the user can read.

## Authentication credentials

Authentication credentials used by Maple are stored locally on the user's device.

Maple does not transmit Spotify, Apple Music, YouTube Music, Deezer, Tidal, or other provider credentials to Maple-operated servers.

Credentials are sent only to the relevant third-party service when required for authentication or API requests.

## Local data

Maple stores application data locally on the user's device, including settings, playback state, provider credentials, local-library information, and other application state required for the application to function correctly.

By default, Maple keeps the tracks you play on disk, so playing them again downloads nothing. This cache takes up to 2 GB, which can be changed in the settings, and Spotify keeps up to 1 GB more of its own files. Tracks you download are kept until you remove them. Played and downloaded tracks are encrypted with a key held in the operating system's keychain, or in a key file only the user can read when no keychain is available. Spotify's files stay encrypted under Spotify's own key. Turning off "Keep played tracks" deletes the played tracks and leaves downloads alone.

## Logs

Maple may write diagnostic logs locally on the user's device.

These logs are not uploaded to Maple-operated servers.

Users may choose to share logs manually when reporting bugs or requesting support.

## Changes to this policy

Material changes to this privacy policy will be published in the Maple source repository.

## Contact

Privacy-related questions may be submitted through the Maple GitHub repository:

https://github.com/Venipa/maple

members-title = Members
members-empty = Start or join a Session to see who is listening with you

# login
login-restoring = Checking your saved session…
login-authorizing = Waiting for authorization in your browser…
login-failed-title = Sign-in failed
login-problem-network = Maple could not reach the music service. Check your internet connection and try again.
login-problem-blocked = The music service is refusing connections from your network. If you use a VPN, try another server or turn it off.
login-problem-cancelled = The sign-in was not approved in the browser, or ran out of time. Start again to finish.
login-sign-in = Sign in with { $provider }
login-connect-cookies = Paste cookies manually
login-cookie-open = Open { $provider }
login-cookie-submit = Continue
login-cookie-hint = Paste the Cookie request header here
login-cookie-step-1 = Open music.youtube.com and make sure you are signed in. An incognito window works best.
login-cookie-step-2 = Press F12, open the Network tab and reload the page.
login-cookie-step-3 = Select any request named "browse" or "next".
login-cookie-step-4 = In Headers, find Cookie under Request Headers, right-click it and copy its value.
login-cookie-step-note = Make sure to paste the whole value, including SAPISID and __Secure-3PAPISID.
login-cookie-header-title = Paste your { $provider } cookies to finish signing in
login-guest-title = Guest mode
login-guest-use = Use Guest mode
login-usage-consent = Help us estimate how many people use Maple.
login-device-code = Enter this code at { $url }
login-account-title = Choose an account
login-account-detail = This session is signed in to more than one Google account. Pick the one Maple should use.
login-profile-title = Choose a profile
login-profile-detail = This account has more than one profile. Pick the one Maple should use.
login-or = or
login-choose-title = Sign in to { $provider }
login-choose-detail = Choose how to sign in to { $provider }.
login-step-label = Step { $step } of { $total }
login-step-sign-in-title = Sign in to { $provider }
login-step-sign-in-detail = Next: add music from your computer, then you're in.
login-step-folders-title = Music on this computer
login-step-folders-detail = Maple plays these next to { $provider }.
login-step-done-title = You're signed in
login-step-done-detail = You're all set.
login-skip = Skip
login-continue = Continue
login-use-another = Use another account
login-premium = Premium
login-free = Free
login-tagline = YouTube Music, at home on your desktop.
login-perks = What Premium unlocks
login-perk-quality = Higher quality audio (256 kbps)
login-perk-ads = No ads, background play
login-perk-downloads = Downloads for offline listening

# album and playlist pages

# artist page
artist-eyebrow = Artist
artist-monthly-listeners = { $count ->
    [one] { $value } monthly listener
   *[other] { $value } monthly listeners
}
artist-popular = Popular
artist-subscribe = Subscribe
artist-subscribed = Subscribed
artist-unsubscribe = Unsubscribe
artist-subscribe-count = Subscribe · { $value }
artist-subscribed-count = Subscribed · { $value }
artist-popular-eyebrow = Explore this artist
artist-popular-empty = Nothing to play from this artist yet
artist-favorite-songs = Your favorite songs
artist-favorite-songs-count = { $count ->
    [one] { $count } song in your Favorites
   *[other] { $count } songs in your Favorites
}
artist-releases = Releases
artist-filter-all = All
artist-filter-singles = Singles
artist-filter-eps = EPs
artist-appears-on = Appears on
album-also-like = You might also like
album-tab-artists = Artists
album-label = ℗ { $label }

# user profile page
user-eyebrow = Profile
user-followers = { $count ->
    [one] { $value } follower
   *[other] { $value } followers
}
user-following = { $count ->
   *[other] { $value } following
}
user-playlists = Public playlists
user-playlists-empty = No public playlists yet

# home page
home-quick-picks = Quick picks
home-quick-picks-empty = Like a few songs and they will show up here
home-greeting = { $part ->
    [morning] Good morning
    [afternoon] Good afternoon
   *[evening] Good evening
}
home-greeting-named = { $part ->
    [morning] Good morning, { $name }
    [afternoon] Good afternoon, { $name }
   *[evening] Good evening, { $name }
}
home-filters = Narrow Home
home-filter-all = All
home-filter-local = Local files
home-shortcuts = Shortcuts
home-recently-added = Recently added
home-favorite-albums = Favorite albums
home-artists = Artists
home-collection-albums = Albums from your collection

# powerbar (quick search)
powerbar-title = Quick search
powerbar-open = Open
powerbar-song = Go to song
powerbar-start = Search songs, albums, artists and playlists
powerbar-start-detail = What you search for and open shows up here next time.
search-field-hint = Search songs, albums, artists
search-top-results = Top results

# search page
search-placeholder = What do you want to listen to?
search-browse = Browse all
search-submit = Search
search-open-link = Open link in Maple
search-recent = Recent searches
search-forget = Remove from history
genre-empty = Nothing to show here yet
search-best-match = Best match
search-no-matches = No matches
search-results = Results
search-artists = Artists
search-albums-playlists = Albums & playlists
search-songs-videos = Songs & videos
search-scopes = Show songs or videos
search-scope-all = All
search-scope-videos = Videos
search-tag = { $kind } ·
search-saved =
    { $count ->
        [one] { $count } song in Library
       *[other] { $count } songs in Library
    }

# song page
song-eyebrow = Song
song-view-album = View album
song-about = About this song
song-album = Album
song-released = Released
song-streams = Streams
song-position = Position
song-label = Label
song-popularity = Popularity
song-disc-track = Disc { $disc }, track { $track }
song-track = Track { $track }
song-credits = Credits
song-performed-by = Performed by
song-details = Genres & details
song-genres = Genres
song-language = Language
song-content = Content
song-explicit = Explicit
song-local = Local file
song-uploaded = Your file, uploaded to YouTube Music
song-file-missing = Maple can't find this file
song-clean = Clean
artist-about = About the artist
artist-about-fallback = Explore the artist's popular songs and releases.
artist-about-open = Go to artist
song-copyright = © { $notice }
track-row-name = { $title } by { $artists }

# tags
tags-edit-title = Edit tags
tags-sheet-song = Song
tags-sheet-album = Album
tags-sheet-details = Details
tags-title = Title
tags-artist = Artist
tags-artists = Artists
tags-add-artist = Add an artist
tags-remove-artist = Remove this artist
tags-track = Track number
tags-track-total = Tracks on release
tags-disc = Disc number
tags-disc-total = Discs in release
tags-album = Album
tags-album-artist = Album artist
tags-year = Year
tags-genre = Genre
tags-composer = Composer
tags-publisher = Publisher
tags-isrc = ISRC
tags-comment = Comment

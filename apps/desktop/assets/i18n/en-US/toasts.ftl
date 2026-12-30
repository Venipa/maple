toast-playlist-created = Playlist created
toast-playlist-renamed = Playlist renamed
toast-playlist-updated = Playlist updated
toast-playlist-cover-changed = Playlist cover changed
toast-playlist-cover-removed = Playlist cover removed
toast-playlist-reorder-ruled = This playlist is sorted by its rules. Change the sort in Smart rules
toast-playlist-ruled = This playlist picks its own songs from its rules
toast-playlist-deleted = Playlist deleted
toast-playlist-working = Working on “{ $name }”
toast-playlist-merged = Merged into “{ $name }”
toast-playlist-merge-kept = Some songs did not arrive. “{ $name }” is still here.
toast-playlist-online = “{ $name }” is on YouTube Music now
toast-playlist-offline = “{ $name }” is only in Maple now
toast-playlist-switch-failed = Not every song could be copied. “{ $name }” is as it was.
toast-playlist-switch-cover = The cover of “{ $name }” could not go along, so nothing changed. Remove the cover and try again.
toast-files-uploading = Uploading { $count ->
    [one] { $count } file
   *[other] { $count } files
}
toast-file-upload-failed = “{ $name }” could not be uploaded
toast-local-delete-failed = { $count ->
    [one] { $count } of { $name } track files could not be deleted
   *[other] { $count } of { $name } track files could not be deleted
}
toast-playlist-added = Playlist added to your library
toast-playlist-removed = Playlist removed from your library
toast-playlist-visibility = Playlist visibility changed
toast-track-added = Added to { $name }
toast-track-held = Already in { $name }
toast-track-removed = Removed from { $name }
toast-track-moved = Moved to { $name }
toast-track-removed-unnamed = Removed from the playlist
toast-playlist-failed = That change could not be saved
toast-playlist-busy = Another change is still running
toast-playlist-signed-out = Sign in to change playlists
toast-playlist-imported = Imported { $name }
toast-playlist-imported-partly = Imported { $name }, leaving out { $count ->
        [one] one song
       *[other] { $count } songs
    } not in your library
toast-playlist-import-empty = None of the songs in { $name } are in your library
toast-playlist-exported = Playlist exported
toast-file-dialog-failed = Could not open the file dialog
toast-cache-moving = Moving your played tracks
toast-cache-moved = Played tracks moved
toast-cache-move-cancelled = Played tracks stay where they were
toast-cache-move-failed = Could not move your played tracks, so they stay where they were
toast-queued-track = { $name } added to the queue
toast-next-track = { $name } plays next
toast-last-track = { $name } plays last
toast-queued-album = Album added to the queue
toast-next-album = Album plays next
toast-last-album = Album plays last
toast-queued-playlist = Playlist added to the queue
toast-next-playlist = Playlist plays next
toast-last-playlist = Playlist plays last
toast-queued-artist = Artist added to the queue
toast-next-artist = Artist plays next
toast-last-artist = Artist plays last
toast-queue-failed = That could not be added to the queue
toast-queued-tracks = { $count ->
    [one] { $count } track added to the queue
   *[other] { $count } tracks added to the queue
}
toast-next-tracks = { $count ->
    [one] { $count } track plays next
   *[other] { $count } tracks play next
}
toast-last-tracks = { $count ->
    [one] { $count } track plays last
   *[other] { $count } tracks play last
}
toast-queue-cleared = Queue cleared
toast-queue-removed-track = Removed { $name } from the queue
toast-queue-removed-tracks = { $count ->
    [one] Removed { $count } track from the queue
   *[other] Removed { $count } tracks from the queue
}
toast-sleep-ended = Sleep timer ended
toast-radio-failed = Could not start radio for { $name }
toast-mix-failed = Could not load the { $name } mix
toast-radio-ran-out = Radio found nothing more to play after { $name }. Press play to try again
toast-similar-failed = Could not find tracks similar to { $name }
toast-open-failed = Could not open { $name }
toast-open-unsupported = { $name } is not an audio file Maple can play
toast-open-all-failed = { $count ->
    [one] { $count } file could not be opened
   *[other] { $count } files could not be opened
}
toast-open-some-failed = Some files could not be opened
toast-sign-in-to-play = { $name } only streams to a signed-in listener
toast-restore-failed = { $name } could not sign back in, so Maple carried on without it
toast-session-invalidated = Your { $name } session was invalidated
toast-sign-in = Sign in
toast-track-unplayable = { $name } could not be played
toast-playback-stopped = Playback stopped after several tracks in a row could not be played
toast-throttled = { $name } is limiting playback for now. Trying again in a moment
toast-stream-dropped = The song stopped downloading before its end. Picking it up where it stopped
toast-still-throttled = { $name } is still limiting playback. Press play to try again
toast-network-blocked = { $name } is refusing connections from your network. If you use a VPN, try another server or turn it off
toast-library-add-failed = { $name } could not be added to your library
toast-library-remove-failed = { $name } could not be removed from your library
toast-library-removed-one = Removed { $name } from your library
toast-playlists-removed = Removed { $count ->
        [one] one playlist
       *[other] { $count } playlists
    } from your library
toast-favorite-removed = Removed { $name } from your favorites
toast-favorite-songs-removed = Removed { $count ->
        [one] one song
       *[other] { $count } songs
    } from your favorites
toast-favorite-albums-removed = Removed { $count ->
        [one] one album
       *[other] { $count } albums
    } from your favorites
toast-favorite-artists-removed = Removed { $count ->
        [one] one artist
       *[other] { $count } artists
    } from your favorites
toast-tracks-removed = Removed { $count ->
        [one] one song
       *[other] { $count } songs
    } from { $name }
toast-tracks-removed-unnamed = Removed { $count ->
        [one] one song
       *[other] { $count } songs
    } from the playlist
toast-unpinned = Unpinned { $name }
toast-tags-saved = Saved the tags for { $name }
toast-tags-failed = The tags could not be saved
toast-output-select-failed = Unable to select { $name }
toast-output-default-failed = Unable to select the system default device
toast-output-direct-failed = Unable to play directly on the device
toast-output-rate-failed = Unable to switch the device's sample rate
toast-library-pin-failed = Could not update the pin.
toast-session-needs-provider = Sign in to a streaming service to start a Session.
toast-session-not-found = No Session goes by that code.
toast-session-provider = This Session plays from { $name }. Sign in to { $name } to join it.
toast-session-full = That Session is full.
toast-session-rate-limited = Too many wrong codes. Try again in a few minutes.
toast-session-too-many = Your network already hosts as many Sessions as it may. End one to start another.
toast-session-unreachable = Could not reach Maple Session. Try again later.
toast-session-failed = The Session could not be started or joined.
toast-session-lost = Lost the connection to the Session
toast-session-ended = Session ended
toast-session-left = You left the Session
toast-session-kicked = The host removed you from the Session
toast-sessions-server-saved = Sessions server saved
toast-sessions-server-empty = Type the address of your server first
toast-sessions-server-malformed = That does not read as a server address
toast-sessions-server-silent = No Maple Sessions server answers at this address, so it was not saved

# trouble
trouble-offline = No connection
trouble-offline-detail = Check your internet connection and try again.
trouble-not-loaded = Could not load
trouble-retry = Try again
trouble-busy = Service is busy
trouble-busy-detail = Too many requests went out at once. Wait a minute and try again.
trouble-blocked = This network is blocked
trouble-blocked-detail = The service is refusing connections from your network. If you use a VPN, try another server or turn it off.
trouble-failed-detail = Something went wrong on the service's side. Try again in a moment.
toast-offline = No connection. Nothing will stream until it is back.
toast-offline-unsupported = { $name } plays downloads only when online.
toast-offline-mode = You are offline. Go online to stream this song.
offline-title = You are offline.
offline-go-online = Go online
toast-download-failed = Could not list the tracks to download.
toast-download-started = Started downloading { $name }
toast-downloads-started = { $count ->
    [one] Started downloading { $count } song
   *[other] Started downloading { $count } songs
}
toast-download-cancelled = Cancelled downloading { $name }
toast-downloads-cancelled = { $count ->
    [one] Cancelled downloading { $count } track
   *[other] Cancelled downloading { $count } tracks
}
toast-settings-broken = Fix line { $name } of settings.json to save changes
toast-tray-unavailable = There is no system tray to put the icon in
toast-link-copied = Link copied
toast-link-sign-in = Sign in to { $name } to open this link
toast-keybind-taken = { $name } no longer has that shortcut
toast-link-unreadable = That link does not lead anywhere Maple can open
toast-theme-link-unreadable = That theme link is damaged or holds something other than a theme
toast-theme-download-failed = Maple couldn't download that theme. Check your connection and try again
toast-theme-install-failed = Cannot install { $name }
toast-theme-delete-failed = Cannot delete { $name }
toast-code-copied = Code copied
toast-session-join-busy = You are already in that session, or a join is still in progress
toast-settings-save-failed = Settings could not be saved
toast-settings-overwritten = settings.json changed on disk, so your last change was not saved
toast-library-scanned = { $count ->
    [one] Library scanned, one song found
   *[other] Library scanned, { $count } songs found
}
toast-scan-failed = Your music folders could not be scanned
toast-folder-removed = Removed { $name }
toast-folder-missing = { $name } is no longer on disk
toast-history-removed = { $count ->
    [one] Removed from history
   *[other] Removed { $count } songs from history
}
toast-history-remove-failed = A song could not be removed from history
toast-history-restore-failed = History could not be restored
toast-history-clear-failed = History could not be cleared

toast-sample-plain = Event has been created
toast-sample-done = Saved to your library
toast-sample-info = Arrive 10 minutes before the event.
toast-sample-warning = Your session ends in five minutes
toast-sample-failed = The server could not be reached
toast-sample-loading = Uploading your tracks
toast-sample-event = Event created
toast-sample-event-detail = Sunday, December 3 at 9:00 AM
toast-sample-delete = Deleted { $name }
toast-sample-undo = Undo
toast-sample-cancel = Cancel
toast-sample-undone = Undone
toast-sample-queued = { $name } added to the queue
toast-sample-long = This toast says a good deal more than the others, so the text has to wrap onto a second and maybe a third line without pushing the close button out of the card
toast-sample-saving = Saving { $name }
toast-sample-saved = Saved { $name }
toast-sample-save-failed = { $name } could not be saved
toast-sample-save-failed-detail = The server answered 503 Service Unavailable
toast-sample-lasting = This one stays until you close it
toast-sample-burst = Toast number { $name }
toast-video-failed = The video couldn't be shown, so the cover stays. The sound plays on

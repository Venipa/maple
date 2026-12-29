# track menu
menu-new-playlist = New playlist
menu-merge-playlist = Merge with playlist…
menu-import-playlist = Import playlist…
menu-no-playlists = No playlists
menu-search-playlists = Search a playlist
menu-add-to-library = Add to Favorites
menu-remove-from-library = Remove from Favorites
menu-remove-tracks-from-playlist = { $count ->
    [one] Remove from playlist
   *[other] Remove { $count } tracks from playlist
}
menu-remove-tracks-from-history = { $count ->
    [one] Remove from history
   *[other] Remove { $count } tracks from history
}
menu-download = Download
menu-remove-download = Remove download
menu-downloading = Downloading. Click to stop
menu-song-radio = Go to song radio
menu-go-to-album = Go to album
menu-go-to-artist = Go to artist
menu-go-to-playlist = Go to playlist
menu-view-details = View details
menu-copy-link = Copy link
menu-select-all = Select all
menu-remove-from-queue = Remove from queue
menu-export-playlist = Export playlist…
menu-add-playlist-to-library = Add to Library
menu-remove-playlist-from-library = Remove from Library
menu-make-playlist-public = Make public
menu-make-playlist-private = Make private
menu-play-artist = Play artist

# playlist editor
menu-copy-link-none = This has no link to share
menu-copy-link-local = Local artists and playlists have no link
menu-selection-title = { $count ->
    [one] { $count } song
   *[other] { $count } songs
}
menu-play-next = { $count ->
    [1] Play next
    [one] Play { $count } track next
   *[other] Play { $count } tracks next
}
menu-add-to-queue = { $count ->
    [1] Add to queue
    [one] Add { $count } track to queue
   *[other] Add { $count } tracks to queue
}
menu-play-last = { $count ->
    [1] Play last
    [one] Play { $count } track last
   *[other] Play { $count } tracks last
}
menu-delete-track-files = { $count ->
    [1] Delete track file
    [one] Delete { $count } track file
   *[other] Delete { $count } track files
}
menu-add-to-playlist = { $count ->
    [1] Add to playlist
    [one] Add { $count } track to playlist
   *[other] Add { $count } tracks to playlist
}

# smart rules
smart-rules-create-title = New smart playlist
smart-rules-edit-title = Smart rules
smart-rules-loading = Reading the rules from the server…
smart-rules-saving = Saving…
smart-rules-failed-title = The rules could not be read
smart-rules-match-all = Match all
smart-rules-match-any = Match any
smart-rules-match-toggle = Match all of these rules, or any of them
smart-rules-of-following = of the following
smart-rules-add-condition = Add condition
smart-rules-add-group = Add group
smart-rules-remove-group = Remove this group
smart-rules-remove-condition = Remove this rule
smart-rules-empty-group = No rules here yet
smart-rules-field = Field
smart-rules-operator = Operator
smart-rules-value-placeholder = Value
smart-rules-range-and = and
smart-rules-true = Yes
smart-rules-false = No
smart-rules-unknown-note = Kept as the server sent it
smart-rules-synced-title = This playlist syncs from a file
smart-rules-synced-message = The next scan can overwrite an edit made here.
smart-rules-sort-label = Sort by
smart-rules-sort-placeholder = title, dateloved, random…
smart-rules-order-none = No direction
smart-rules-order-asc = Ascending
smart-rules-order-desc = Descending
smart-rules-order-toggle = Sort direction
smart-rules-limit-label = Limit
smart-rules-limit-placeholder = All matches
smart-rules-problem-empty-group = The group holds no rules
smart-rules-problem-missing-field = The condition names no field
smart-rules-problem-range = A range takes a lower and an upper bound
smart-rules-problem-days = A day count takes a number
smart-rules-problem-playlist = A playlist rule takes a playlist
smart-rules-problem-truth = The rule takes a truth value
smart-rules-problem-compared = The value does not fit the rule
smart-rules-problem-boolean = A boolean field takes a truth value
smart-rules-problem-bad-order = The order is asc or desc

# playlist editor
playlist-name-placeholder = Playlist name
playlist-create-title = Create playlist
playlist-edit-title = Edit playlist
playlist-keep-online = Keep on YouTube Music
playlist-keep-online-detail = So your phone has it too
playlist-keep-online-signed-out = Sign in to use this
playlist-upload-files = Upload my files too
playlist-upload-files-detail = Only you can play them
playlist-goes-offline = It goes away on your phone, and its link stops working.
playlist-merge-title = Merge into “{ $name }”?
playlist-merge-added = Songs that are added
playlist-merge-skipped = Already there, skipped
playlist-merge-after = “{ $name }” then has
playlist-merge-songs = { $count ->
    [one] { $count } song
   *[other] { $count } songs
}
playlist-merge-lost = Its cover and link go too. People you share it with lose it.
playlist-merge-offline = “{ $name }” is only in Maple. Your phone will not have these songs.
playlist-merge-stuck = { $count ->
    [one] { $count } song is no longer on YouTube, so “{ $name }” will stay.
   *[other] { $count } songs are no longer on YouTube, so “{ $name }” will stay.
}
playlist-merge-too-many = A YouTube playlist holds 5,000 songs. These are too many.
playlist-merge-failed = Maple can't read these playlists right now
playlist-merge-delete = Delete “{ $name }”. This cannot be undone.
playlist-merge-apply = Merge and delete
playlist-merge-only = Merge
playlist-cover-choose = Choose picture
playlist-cover-remove = Remove cover
playlist-cover-unopenable = Maple can't open this file
playlist-cover-too-large = This picture is larger than 40 MB
playlist-cover-not-a-picture = This file is not a JPEG, PNG or WebP picture

# cover viewer
playlist-delete-title = Delete playlist
playlist-again-title = Add it again?
playlist-again-confirm = This track is already in “{ $name }”. Add another copy?
playlist-again-add = Add again

# confirm

# cover viewer
cover-view = View cover
cover-zoom-in = Zoom in
cover-zoom-out = Zoom out
cover-zoom-fit = Fit to window

# confirm
confirm-delete-track-files-title = Delete track files?
confirm-delete-track-files = The file(s) will be permanently deleted from disk. This cannot be undone.
confirm-remove-downloads-title = Remove all downloads?
confirm-remove-downloads = Every song you downloaded is deleted from this computer, from every service. They stream again until you download them once more.
confirm-remove-local-folder-title = Remove this folder?
confirm-remove-local-folder = { $path } leaves your library. The files on disk are kept.
confirm-reset-keybinds-title = Reset all shortcuts?
confirm-reset-keybinds = Every shortcut you changed goes back to its default.
confirm-delete-named = Delete “{ $name }”? This cannot be undone.

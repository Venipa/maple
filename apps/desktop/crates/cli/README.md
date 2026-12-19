# cli

Maple's command line: control a running Maple from a terminal or a script. 
It is the same `maple` binary the app starts from, so there is nothing else to install.

```sh
maple toggle
maple current | jq .track.title
maple search crescent shaped depression | fzf | awk '{print $NF}' | xargs maple play-next
```

## Commands

| Command | What it does |
|---|---|
| `maple` | Start Maple, or bring the running one to the front |
| `maple <file\|link>...` | Play files, or open a provider's link, as a file manager's "Open With" does |
| `maple play` / `pause` / `toggle` | Resume, pause, or switch between the two |
| `maple play <file\|link>...` | Play now; the rest of the queue carries on after |
| `maple play -s <query> [-t TYPE]` | Find the best hit of a search and play it now |
| `maple next` / `prev` | Skip to the next track, or go back to the previous one |
| `maple seek <0-100\|TIME\|±STEP>` | Jump to a percent of the current track, a time such as `1:30`, or a step such as `+10` |
| `maple current` | Print what plays now as JSON, or `null` when nothing is loaded |
| `maple queue` | Print the queue: what played, what plays and what follows, without changing it |
| `maple lyrics` | Print the lyrics of the current track, without looking any up |
| `maple like [on\|off\|toggle]` | Print or change whether the current track is a favorite |
| `maple dislike [on\|off\|toggle]` | Print or change whether the current track is disliked |
| `maple watch [--position]` | Print what plays again on every change, one line of JSON each, until stopped |
| `maple volume [N\|+N\|-N]` | Print the volume, set it from 0 to 100, or step it |
| `maple mute [on\|off\|toggle]` | Print or change whether playback is muted |
| `maple shuffle [on\|off\|toggle]` | Print shuffle, or switch it |
| `maple repeat [off\|all\|one]` | Print repeat, or set it |
| `maple add <file\|link>...` | Queue after the tracks queued by hand |
| `maple play-next <file\|link>...` | Queue right after the current track |
| `maple add -s <query> [-t TYPE]` | Queue the best hit of a search, the one `search` lists first |
| `maple play -s <query> --local` | Search the local library instead of the current provider; `add` and `play-next` take `--local` too |
| `maple search <query> [-t TYPE] [-n N]` | Search the current provider |
| `maple providers` | List the providers and which one is current |
| `maple provider [slug]` | Print the current provider, or switch to one that has an account |
| `maple completions <shell>` | Print a completion script for bash, zsh, fish, elvish or PowerShell |
| `maple -v` | Print the version |

`TYPE` is `song`, `album`, `artist` or `playlist`; `-s` takes a song unless told otherwise. `maple <command> --help` describes each one.

`--local` (`-l`) finds the best match in the local library with the same ranking the search page uses, and asks no provider. An album, artist or playlist queues all of its local songs. With no match, the command prints `nothing found for '<query>'`, exits with 1 and leaves playback as it is.

`like` prints `on` or `off`; `--json` prints the state as a boolean. `on` and `off` are
idempotent, and `toggle` flips the current track's favorite state. The same state appears in
`maple current` as `liked`.

`dislike` works the same way and appears in `maple current` as `disliked`. A track keeps one rating,
so a dislike drops its like and a like drops its dislike. YouTube does not say which tracks were
disliked before, so Maple only reports dislikes made since it started; `off` takes back an earlier
one all the same.

`mute` prints `on` or `off`; `--json` prints a boolean. Muting remembers the current volume for
unmute, and a volume change while muted clears that remembered level.

### Queueing

`play`, `add` and `play-next` take files and links together, and play or queue them in the order
given. `play` puts them right after the current track and skips to them, as `play-next` and then
`next` would, so the queue carries on once they end:

- A relative path is taken from the folder the command runs in. A file that does not exist is
  refused before anything is sent.
- A link has to belong to the current provider: a track, an album, a playlist or an artist, whose
  top tracks are queued. A link of another provider is refused with both names, switch first with
  `maple provider`.
- Everything is fetched before anything is queued. When one item fails, nothing is queued and the
  command says which item it was.

### Seeking

`seek` takes a bare number as a percent, as it always has, a time as `1:30` or `1:02:03`, and a
step from where the track plays as `+10`, `-10` or `-1:30`, in seconds. A step stays inside the
track, so `-10` near the start goes back to it. Bound to keys, as in Hyprland:

```
bind = SUPER, right, exec, maple seek +10
bind = SUPER, left, exec, maple seek -10
```

### Searching

The words of a query need no quotes, `maple search one more time` works as it is. Quote them
when they hold characters the shell reads first, such as `'`, `?`, `&` or `!`:

```sh
maple play -s "What's Up?"
```

`search` ranks the provider's answers against your library the way the search page does. Each row
ends in the link `add` and `play-next` take:

```
type    title          by         length  link
song    One More Time  Daft Punk  5:20    https://music.youtube.com/watch?v=…
album   Discovery      Daft Punk          https://music.youtube.com/browse/…
```

Hits without a link to act on, such as an artist no provider id names, are left out.

### Output

Text is for reading: a bare word for a single value, a table with a header for a list. `current`
is JSON either way.

`--json` prints any answer as one line of JSON for a script, without an envelope:

```sh
maple volume --json          # 80
maple providers --json       # [{"slug":"youtube","stored":true,"current":true},…]
maple search daft punk --json | jq -r '.[0].link'
```

`current` answers:

```json
{
  "state": "playing",
  "track": {
    "id": "…",
    "title": "One More Time",
    "artists": ["Daft Punk"],
    "album": "Discovery",
    "cover": "https://…",
    "duration": 320
  },
  "position": 75,
  "volume": 80,
  "shuffle": false,
  "repeat": "off",
  "provider": "youtube",
  "liked": true,
  "disliked": false,
  "origin": { "kind": "album", "id": "…", "name": "Discovery" }
}
```

`queue` answers a read-only snapshot in play order, without mutating playback or fetching
anything from a provider. Each track carries `id`, `title`, `artists`, `album`, `cover` and
`duration`, and a `kind`: `context` for the collection being played, `queued` for a track added
by hand, or `suggested` for a recommendation, when that is known. At most 100 previous and 100 upcoming tracks are listed (`wire::QUEUE_LIMIT`), most
recent previous and next upcoming first in play order, with `truncated` set when either was cut:

```sh
maple queue
maple queue --json | jq '.upcoming[].track.title'
```

```json
{"previous":[],"current":{"track":{"id":"…","title":"One More Time","artists":["Daft Punk"],"album":"Discovery","cover":"https://…","duration":320},"kind":"context"},"upcoming":[],"truncated":false}
```

An empty queue prints `Queue is empty.` as text, and the same shape with empty lists and a
`null` current as JSON.

`state` is `playing`, `paused`, `loading` or `idle`. Times are whole seconds, the volume a percent.
`provider` is the slug `maple providers` lists, `local` for a file. `origin` is what the track was
queued from, `null` when it was queued on its own; its `kind` is `album`, `playlist`, `artist`,
`radio`, `liked` or `local`.

### Watching

`watch` prints what plays as `current` does, then again on every change of the track, the state,
the volume, shuffle, repeat or the rating, one line of JSON each, for a status bar to follow without asking
every second. `--position` also prints a line every second while a track plays, for a clock.

```sh
maple watch | jq --unbuffered -r '.track.title // ""'
maple watch --position > nowplaying.json    # read by a stream overlay
```

A line is `null` while nothing is loaded. It runs until stopped, and ends with code 0 when Maple
quits. With nothing reading its lines any more, as after `| head -1`, it ends at its next line, as
`tail -f` does, so within a second with `--position` and at the next change without.

### Exit codes

| Code | Meaning |
|---|---|
| 0 | Done |
| 1 | Maple refused the command, or did not answer |
| 2 | The command line is wrong; nothing was sent |
| 3 | Maple is not running |

A command never starts Maple: with none running it exits with 3.

### Completions

```sh
maple completions bash > ~/.local/share/bash-completion/completions/maple
maple completions zsh > "${fpath[1]}/_maple"
maple completions fish > ~/.config/fish/completions/maple.fish
```

## How it works

A command starts a second, short-lived `maple` process. It reads the command line, sends the
command to the running Maple over the instance socket, prints the answer and exits. It never
opens a window, a log file or a runtime.

```
maple next                                     running Maple
───────────                                     ──────────────
cli::parse  → CommandType::Remote               single::serve reads one line
single::connect, wire::exchange   ── request ─▶ state::Control::answer
                                                  → Playback, Queue, Session, Library
print, exit with its code         ◀── reply ───
```

The socket is the one that keeps Maple to a single instance. It lives where only your account
can reach it:

| Platform | Socket |
|---|---|
| Linux | `$XDG_RUNTIME_DIR/maple.sock`, or `$XDG_RUNTIME_DIR/app/<id>/` in Flatpak |
| macOS | the per-user temporary folder |
| Windows | the named pipe `maple.sock`, open to your account only |

A debug build uses `maple-dev.sock`, so it never talks to an installed Maple.

A Flatpak Maple is reached from inside its sandbox, so run commands through it:
`flatpak run <id> next`.

### Protocol

One line of JSON each way: the request, then the reply. A watch is the one exception: its reply
comes again on every change, on the same connection, until the command line hangs up.

```
→ {"v":1,"body":{"playback":"next"}}
→ {"v":1,"body":{"playback":{"volume":{"by":5}}}}
→ {"v":1,"body":{"queue":"snapshot"}}
→ {"v":1,"body":{"queue":{"add":[{"search":{"text":"one more time","kind":"song"}}]}}}
→ {"v":1,"body":{"watch":{"position":false}}}
← {"v":1,"body":"done"}
← {"v":1,"body":{"value":{"volume":80}}}
← {"v":1,"body":{"failed":{"no-account":"YouTube Music"}}}
```

`v` is `wire::VERSION`. A line of another version is refused before its body is read, so an older
or newer Maple never misreads a command. Bump it on any change an older Maple would misread.
The types of `body` are `commands::Request` and `wire::Reply`; they are the contract, so a field
is added, never renamed or removed, without a bump.

A line that does not start with `{` is the older hand-off of files and links, one per line, which
a file manager's launch still uses.

## Layout

| File | What it holds |
|---|---|
| `args.rs` | The clap command line, kept apart from the protocol types and turned into a `CommandType` |
| `commands.rs` | `CommandType`, and the `Request` sent over the socket |
| `wire.rs` | The envelope, `Reply`, the answer types and `Failure` |
| `run.rs` | Sending a request, printing the answer, exit codes |
| `item.rs` | Telling paths from links, and `file://` URIs |

Outside this crate:

- `crates/state/src/control.rs` carries a `Request` out against the app's state.
- `crates/maple/src/single.rs` is the socket, `crates/maple/src/console.rs` the Windows
  console, and `main.rs` calls `cli::parse` before anything else starts.

The crate knows nothing of GPUI or of the app's state, so it can be built and read on its own.

### Adding a command

1. Add the variant to its group in `commands.rs`, with a `///` naming the command it stands for.
2. Add the subcommand to `Sub` in `args.rs` and map it in `into_command`.
3. Carry it out in `state::Control`. Go through `Playback` for anything that plays, read the
   `shown_*` values, and answer only once the work is done.
4. If it answers with something new, add a `wire::Value` and print it in `run::show` and
   `run::json`.
5. List it in the table above.

## Backlog

- **Messages through Fluent.** Errors, table headers, statuses and `--help` are in English in
  the code for now. They move to `assets/i18n/en-US/main.ftl`, in the language the running
  Maple uses or, for `--help` with none running, the system's.

`lyrics` answers what Maple already holds for the track shown, and never looks anything up. Its `state` is `ready`,
`loading`, `missing`, `instrumental`, `failed`, `disabled` when lyrics are off in the settings, or
`idle` when nothing is loaded; only `ready` has `lines`. A synced text gives each line the time it
starts at in milliseconds (`start_ms`, `null` for plain lyrics), and `current` and `next` are the
line sung now and the one after it, picked from the playback position when the command runs.
Before the first line `current` is `null`, and after the last `next` is. A line carries its
`romanized` form when its script has one. At most 500 lines are listed (`wire::LYRICS_LIMIT`),
with `truncated` set when there were more; `current` and `next` are picked before the cut. The
text form prints one line each, with its time when synced and its romanization under it:

```sh
maple lyrics
maple lyrics --json | jq -r .current.text
```

```json
{"state":"ready","source":"lrclib","instrumental":false,"synced":true,"current":{"start_ms":62500,"text":"…","romanized":null},"next":{"start_ms":65000,"text":"…","romanized":null},"lines":[{"start_ms":62500,"text":"…","romanized":null}],"truncated":false}
```

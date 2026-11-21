# maple-sessions

The server behind Maple Sessions.

## Run

```sh
docker build -t maple-sessions .
docker run -d -p 8080:8080 --name maple-sessions maple-sessions
```

Or without Docker: `cargo run --release`.

| Variable          | Default                | Meaning                                                  |
| ----------------- | ---------------------- | -------------------------------------------------------- |
| `PORT`            | `8080`                 | Port to listen on                                        |
| `RUST_LOG`        | `maple_sessions=info` | Log level                                                |
| `MAX_CONNECTIONS` | `100000` in the image  | People connected at once, about 9 KiB each while idle   |
| `TRUSTED_PROXIES` | Cloudflare's ranges   | Comma-separated proxy ranges whose `CF-Connecting-IP` is believed |

Put it behind a reverse proxy with TLS and WebSocket upgrades allowed.

## Endpoints

| Path          | Answer                                          |
| ------------- | ----------------------------------------------- |
| `GET /`       | `maple-sessions`                               |
| `GET /health` | `ok` while the server is up                     |
| `GET /ws`     | The WebSocket Maple connects to                |

`maple-sessions health` exits with 0 while the local server answers `/health`. The Docker image
uses it as its health check.

## Use it in Maple

Settings → Playback → Sessions: turn off **Use the official Maple Sessions server**, type the
server's address, such as `wss://sessions.example.com`, and press **Save**. Maple keeps it only
once `/health` answers.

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
| `TRUSTED_PROXIES` | Cloudflare's ranges   | Comma-separated proxy ranges (CIDR, such as `203.0.113.0/24`) whose `X-Forwarded-For` and `CF-Connecting-IP` are believed |

Put it behind a reverse proxy with TLS and WebSocket upgrades allowed. The server believes
`X-Forwarded-For` only from a peer on loopback, a private network (`10/8`, `172.16/12`,
`192.168/16`, `fc00::/7`) or a `TRUSTED_PROXIES` range. A proxy anywhere else has to be listed
there, or every client is counted as the proxy's address.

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

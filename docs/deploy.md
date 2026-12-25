# Deploying Mael

Mael runs as one container (`mael-server`) with one volume. It does **not** bring its own reverse proxy: your existing nginx on the host terminates TLS and proxies to it. See [ADR 0009](adr/0009-hosting-behind-host-nginx.md).

## 1. Prerequisites

- A server with Docker and the Compose plugin.
- Your host nginx, and a hostname with a TLS certificate (for example `mail.example.com`).

## 2. Configure

```sh
git clone https://github.com/fmgoliveira/mael.git && cd mael/deploy
cp .env.example .env
openssl rand -base64 32        # paste into MAEL_MASTER_KEY
$EDITOR .env                   # set MAEL_MASTER_KEY and MAEL_PUBLIC_URL=https://mail.example.com
```

Every variable is explained in [`deploy/.env.example`](../deploy/.env.example). **Back up `MAEL_MASTER_KEY` somewhere separate from your data backups.** It seals your account passwords and tokens; without it a restored database cannot connect to your mail accounts.

## 3. Start

```sh
docker compose up -d --build
docker compose ps                         # STATUS should become "healthy"
curl http://127.0.0.1:8080/api/v1/health  # {"status":"ok","version":"..."}
```

The port is published on `127.0.0.1` only, so nothing outside the machine can reach the server without going through nginx.

## 4. Create your account

```sh
docker compose exec -it mael-server mael-server user create --email you@example.com
```

It asks for a password (at least 12 characters) and prints an `otpauth://` link. Add it to your authenticator app (paste it, or turn it into a QR code). Only one owner account can exist.

## 5. Put nginx in front

1. Copy [`deploy/nginx.example.conf`](../deploy/nginx.example.conf) into your nginx configuration, set `server_name` and the certificate paths, then `nginx -t && nginx -s reload`.
2. In `.env` set `MAEL_TRUST_PROXY=true` and `docker compose up -d`. This makes Mael believe `X-Forwarded-For` / `X-Forwarded-Proto` (used for login rate limiting and audit logs). Only enable it while the container port is bound to `127.0.0.1` as shipped.

What the example config does and why:

| Setting | Why |
|---|---|
| `proxy_http_version 1.1` + `Upgrade` / `Connection` headers on `/api/v1/events` | The live-update WebSocket |
| `proxy_read_timeout 3600s` there | The socket idles for long periods; the default 60 s would drop it |
| `client_max_body_size 50m` | Attachments |
| `location = /api/v1/uploads/large` with `proxy_request_buffering off` and `client_max_body_size 1100m` | Large files for download links are streamed to disk, never held in memory (see below) |
| `location /s/` with `access_log off` | Public download links; the secret is in the path |
| `X-Forwarded-*` headers | Real client address and scheme |

Check it end to end: `curl https://mail.example.com/api/v1/health`.

### Download links for large attachments

When a message's attachments add up to more than 20 MB (your setting), Mael offers to send them as a link to the file on your server instead. Anyone who has the address can download the file, with no sign-in, until it expires (1, 7, 14 or 30 days; 14 by default) or you revoke it under **Settings → Shared files**.

- Set `MAEL_PUBLIC_URL` (for example `https://mail.example.com`): links are built from it, and none can be made without it.
- `MAEL_SHARE_MAX_FILE` (default `1G`) is the largest file and `MAEL_SHARE_MAX_TOTAL` (default `5G`) is the most that live links may host together. Both take a size such as `500M` or `5G`. The server enforces them; the app only shows them.
- Addresses are 256 random bits. Only their hash is stored, so the address cannot be shown again later: copy it when it is made. Unknown, expired and revoked links all answer with the same `404`, and an address that keeps asking for links that do not exist is slowed down (20 misses a minute).
- Links only work while the server is running and reachable. Once a link expires or is revoked, an hourly sweep deletes the file, unless the same content is also a mail attachment, which is kept.
- The `nginx.example.conf` blocks above must be in place: `/s/` has to reach Mael, and uploads of large files need `proxy_request_buffering off` and a body limit of at least `MAEL_SHARE_MAX_FILE`.

## 6. Backups

```sh
# Consistent snapshot while the server keeps running (database + blobs, no master key):
docker compose exec mael-server mael-server backup --to /data/backups/$(date +%F)
# Copy the folder out of the volume, for example:
docker cp mael-server:/data/backups/$(date +%F) ./mael-backup-$(date +%F)
```

The destination must be empty or absent. To restore onto a fresh volume (same `MAEL_MASTER_KEY`):

```sh
docker compose down
docker volume rm deploy_mael-data          # only if you really want to replace the old data
docker compose run --rm --no-deps -v "$PWD/mael-backup-2026-12-05:/backup:ro" mael-server restore --from /backup
docker compose up -d
```

`restore` refuses to overwrite an existing database and tells you if the configured master key cannot open the restored secrets.

See [server-api.md](server-api.md) for the endpoints this server exposes.

## 7. Updating

```sh
git pull && docker compose up -d --build
```

Database migrations run automatically at start. Take a backup first.

### Faster: use a released image instead of building

Building the Rust server takes a long time on a small machine (the first build compiles every
dependency). Every release tag (`v*`) publishes a ready image to GitHub's container registry. To use it,
set this in `deploy/.env` (the tag is the release, `latest` follows the newest one):

```sh
MAEL_IMAGE=ghcr.io/fmgoliveira/mael:v0.3.0
```

then update with `docker compose pull && docker compose up -d` (not `--build`, which would build
it again). If the package is private, run `docker login ghcr.io` once with a token that can read
packages, or make the package public in the repository's Packages settings. The image is built for
x86-64 only.

When you do build locally, the Dockerfile keeps its dependency cache between builds (BuildKit
cache mounts), so only the first build is slow; `docker builder prune` or `--no-cache` throws that
cache away. Local builds use the `fast` Cargo profile (no LTO, parallel codegen: much quicker to
build, a few percent slower to run); `docker compose build --build-arg PROFILE=release` gives the
full release optimisation.

## Troubleshooting

- **Container exits immediately:** `docker compose logs mael-server`. A missing or malformed `MAEL_MASTER_KEY` is reported by name.
- **Live updates drop after a minute:** the WebSocket location block (or its `proxy_read_timeout`) is missing in nginx.
- **Everyone appears to come from `172.x`/`127.0.0.1`:** `MAEL_TRUST_PROXY` is not `true`, or nginx does not send `X-Forwarded-For`.

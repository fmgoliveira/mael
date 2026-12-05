# ADR 0009: Hosting behind the host's nginx (D9)

- Status: accepted (2026-12-05)
- Plan reference: `docs/PLAN.md` §2 D9, §4.6

## Context

Francisco already runs nginx on the host and terminates TLS there. A second proxy in the compose file would fight over ports and certificates.

## Decision

`deploy/docker-compose.yml` runs only `mael-server`, bound to `127.0.0.1:8080` over plain HTTP. TLS, hostnames and certificates belong to the host nginx. `deploy/nginx.example.conf` documents what is needed:

- `proxy_http_version 1.1` plus `Upgrade` / `Connection` headers for `/api/v1/events`.
- `proxy_read_timeout 1h` for the WebSocket.
- `client_max_body_size 50m` for attachments.
- `X-Forwarded-*` headers; the server trusts them only from the proxy.

OAuth redirect URIs use the public hostname, so the server requires `MAEL_PUBLIC_URL`.

## Consequences

- Smaller compose file and no certificate logic in Mael.
- Misconfigured proxies (missing upgrade headers) break live sync; the example config and a health endpoint make this diagnosable.
- Reachable from outside the network as soon as nginx exposes it; this is noted in the plan's open questions.

## Alternatives considered

- **Bundled Caddy or nginx:** one-command install, but conflicts with the existing host proxy.
- **Server terminates TLS itself:** more code and certificate renewal inside Mael.

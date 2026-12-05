# mael-imap

IMAP/SMTP provider adapter. This directory also holds the integration-test harness used by the
adapter's real-protocol tests.

## Running the integration tests locally

The tests need a [GreenMail](https://greenmail-mail-test.github.io/greenmail/) server. They are
behind the `imap-it` feature, and a test is skipped (with a note on stderr) when no server is
listening.

```sh
docker run -d --name mael-greenmail -p 3025:3025 -p 3143:3143 \
  -e GREENMAIL_OPTS="-Dgreenmail.setup.test.smtp -Dgreenmail.setup.test.imap \
-Dgreenmail.hostname=0.0.0.0 -Dgreenmail.auth.disabled" \
  greenmail/standalone:2.1.3

cargo test -p mael-imap --features imap-it

docker rm -f mael-greenmail
```

| Variable | Default | Meaning |
|---|---|---|
| `MAEL_IT_HOST` | `127.0.0.1` | Server host |
| `MAEL_IT_IMAP_PORT` | `3143` | Plain IMAP port |
| `MAEL_IT_SMTP_PORT` | `3025` | Plain SMTP port |

When `CI` is set (as on GitHub Actions) an unreachable server fails the test instead of
skipping it.

## Writing tests

`tests/support/mod.rs` provides:

- `TestServer::connect()`: finds the server, or returns `None` so the test can return early.
- `server.new_user()`: a unique mailbox, so tests run in parallel without interfering. With
  authentication disabled GreenMail creates it on first login.
- `user.seed(folder, &[(raw, seen)])`: creates the folder and appends messages.
- `user.deliver(from, subject, body)`: delivers through SMTP like an outside sender.
- `user.imap()`: a minimal logged-in IMAP client for inspecting the server state.

GreenMail does not advertise `SPECIAL-USE`, so folder roles are inferred from names such as
`Sent` and `Drafts`.

//! Test harness for a real IMAP/SMTP server (GreenMail).
//!
//! Every test creates its own user, so tests can run in parallel against one server. GreenMail
//! runs with authentication disabled: any login name creates a mailbox on first use.
//!
//! Addresses come from `MAEL_IT_HOST`, `MAEL_IT_IMAP_PORT` and `MAEL_IT_SMTP_PORT`
//! (defaults `127.0.0.1`, `3143`, `3025`). Locally a test is skipped, with a note on stderr,
//! when nothing listens there; in CI (`CI` set) an unreachable server is a failure.

#![allow(dead_code)]

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

/// A reachable test server.
#[derive(Debug, Clone)]
pub struct TestServer {
    pub host: String,
    pub imap_port: u16,
    pub smtp_port: u16,
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

impl TestServer {
    /// Finds the server, or `None` when it is not running (the caller should return early).
    pub async fn connect() -> Option<Self> {
        let host = std::env::var("MAEL_IT_HOST").unwrap_or_else(|_| "127.0.0.1".into());
        let port = |name: &str, default: u16| {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        };
        let s = Self {
            imap_port: port("MAEL_IT_IMAP_PORT", 3143),
            smtp_port: port("MAEL_IT_SMTP_PORT", 3025),
            host,
        };
        let reachable = tokio::time::timeout(
            Duration::from_secs(2),
            TcpStream::connect((s.host.as_str(), s.imap_port)),
        )
        .await
        .is_ok_and(|r| r.is_ok());
        if reachable {
            Some(s)
        } else if std::env::var_os("CI").is_some() {
            panic!(
                "IMAP test server not reachable at {}:{} (required in CI)",
                s.host, s.imap_port
            );
        } else {
            eprintln!(
                "SKIPPED: no IMAP test server at {}:{}; see server/crates/providers/imap/README.md",
                s.host, s.imap_port
            );
            None
        }
    }

    /// A new unique account on the server.
    pub fn new_user(&self) -> TestUser {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let unique = format!(
            "{}-{n}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos() % 1_000_000_000_000)
        );
        let name = format!("user{unique}");
        TestUser {
            server: self.clone(),
            // GreenMail creates the mailbox of an SMTP recipient under its full address, so the
            // address doubles as the IMAP login.
            login: format!("{name}@localhost"),
            email: format!("{name}@localhost"),
            password: "secret".into(),
        }
    }
}

/// One mailbox owner.
#[derive(Debug, Clone)]
pub struct TestUser {
    pub server: TestServer,
    pub login: String,
    pub email: String,
    pub password: String,
}

impl TestUser {
    /// Opens a logged-in IMAP session.
    pub async fn imap(&self) -> Imap {
        let stream = TcpStream::connect((self.server.host.as_str(), self.server.imap_port))
            .await
            .expect("connect");
        // Small request/response writes would otherwise stall on Nagle + delayed ACK.
        stream.set_nodelay(true).expect("nodelay");
        let mut c = Imap {
            stream: BufReader::new(stream),
            tag: 0,
        };
        let greeting = c.read_line().await;
        assert!(greeting.starts_with("* OK"), "greeting: {greeting}");
        c.ok(&format!("LOGIN \"{}\" \"{}\"", self.login, self.password))
            .await;
        c
    }

    /// Creates `folder` (if needed) and appends the messages. Each is `(raw, seen)`.
    /// Returns the folder's message count afterwards.
    pub async fn seed(&self, folder: &str, messages: &[(&[u8], bool)]) -> u32 {
        let mut c = self.imap().await;
        if !folder.eq_ignore_ascii_case("INBOX") {
            c.cmd(&format!("CREATE \"{folder}\"")).await; // may already exist
        }
        for (raw, seen) in messages {
            c.append(folder, raw, *seen).await;
        }
        let n = c.select(folder).await;
        c.logout().await;
        n
    }

    /// Delivers a message through SMTP, as an outside sender would.
    pub async fn deliver(&self, from: &str, subject: &str, body: &str) {
        let stream = TcpStream::connect((self.server.host.as_str(), self.server.smtp_port))
            .await
            .expect("smtp connect");
        let mut r = BufReader::new(stream);
        smtp_expect(&mut r, "220").await;
        for (line, code) in [
            ("EHLO test.local".to_owned(), "250"),
            (format!("MAIL FROM:<{from}>"), "250"),
            (format!("RCPT TO:<{}>", self.email), "250"),
            ("DATA".to_owned(), "354"),
        ] {
            r.get_mut()
                .write_all(format!("{line}\r\n").as_bytes())
                .await
                .unwrap();
            smtp_expect(&mut r, code).await;
        }
        let msg = format!(
            "From: {from}\r\nTo: {}\r\nSubject: {subject}\r\nMessage-ID: <{}@test.local>\r\n\r\n{body}\r\n.\r\n",
            self.email,
            COUNTER.fetch_add(1, Ordering::Relaxed)
        );
        r.get_mut().write_all(msg.as_bytes()).await.unwrap();
        smtp_expect(&mut r, "250").await;
        r.get_mut().write_all(b"QUIT\r\n").await.unwrap();
    }
}

async fn smtp_expect(r: &mut BufReader<TcpStream>, code: &str) {
    loop {
        let mut line = String::new();
        r.read_line(&mut line).await.unwrap();
        assert!(line.starts_with(code), "expected {code}, got {line:?}");
        if line.as_bytes().get(3) != Some(&b'-') {
            return;
        }
    }
}

/// A minimal IMAP client, just enough to seed and inspect mailboxes in tests.
pub struct Imap {
    stream: BufReader<TcpStream>,
    tag: u32,
}

impl Imap {
    async fn read_line(&mut self) -> String {
        let mut line = String::new();
        tokio::time::timeout(Duration::from_secs(10), self.stream.read_line(&mut line))
            .await
            .expect("imap read timed out")
            .expect("imap read");
        line.trim_end().to_owned()
    }

    /// Sends a command and returns every response line, tagged status last.
    pub async fn cmd(&mut self, command: &str) -> Vec<String> {
        self.tag += 1;
        let tag = format!("a{}", self.tag);
        self.stream
            .get_mut()
            .write_all(format!("{tag} {command}\r\n").as_bytes())
            .await
            .unwrap();
        self.collect(&tag).await
    }

    async fn collect(&mut self, tag: &str) -> Vec<String> {
        let mut lines = Vec::new();
        loop {
            let l = self.read_line().await;
            let done = l.starts_with(&format!("{tag} "));
            lines.push(l);
            if done {
                return lines;
            }
        }
    }

    /// Runs a command that must succeed.
    pub async fn ok(&mut self, command: &str) -> Vec<String> {
        let lines = self.cmd(command).await;
        let last = lines.last().cloned().unwrap_or_default();
        assert!(last.contains(" OK"), "`{command}` failed: {last}");
        lines
    }

    /// Selects a mailbox and returns its message count.
    pub async fn select(&mut self, folder: &str) -> u32 {
        let lines = self.ok(&format!("SELECT \"{folder}\"")).await;
        lines
            .iter()
            .find_map(|l| {
                l.strip_prefix("* ")
                    .and_then(|r| r.strip_suffix(" EXISTS"))
                    .and_then(|n| n.parse().ok())
            })
            .unwrap_or(0)
    }

    /// Appends one message with a literal.
    pub async fn append(&mut self, folder: &str, raw: &[u8], seen: bool) {
        self.tag += 1;
        let tag = format!("a{}", self.tag);
        let flags = if seen { "(\\Seen) " } else { "" };
        let head = format!("{tag} APPEND \"{folder}\" {flags}{{{}}}\r\n", raw.len());
        self.stream
            .get_mut()
            .write_all(head.as_bytes())
            .await
            .unwrap();
        let cont = self.read_line().await;
        assert!(cont.starts_with('+'), "APPEND continuation: {cont}");
        self.stream.get_mut().write_all(raw).await.unwrap();
        self.stream.get_mut().write_all(b"\r\n").await.unwrap();
        let lines = self.collect(&tag).await;
        let last = lines.last().cloned().unwrap_or_default();
        assert!(last.contains(" OK"), "APPEND failed: {last}");
    }

    /// Fetches the raw text of message `seq` (1-based) from the selected mailbox.
    pub async fn fetch_raw(&mut self, seq: u32) -> Vec<u8> {
        self.tag += 1;
        let tag = format!("a{}", self.tag);
        self.stream
            .get_mut()
            .write_all(format!("{tag} FETCH {seq} BODY.PEEK[]\r\n").as_bytes())
            .await
            .unwrap();
        let first = self.read_line().await;
        let open = first.rfind('{').expect("literal in FETCH response");
        let len: usize = first[open + 1..first.len() - 1]
            .parse()
            .expect("literal size");
        let mut buf = vec![0u8; len];
        self.stream.read_exact(&mut buf).await.unwrap();
        self.collect(&tag).await;
        buf
    }

    /// UIDs in the selected mailbox, ascending.
    pub async fn uids(&mut self) -> Vec<u32> {
        let lines = self.ok("UID SEARCH ALL").await;
        let mut v: Vec<u32> = lines
            .iter()
            .filter_map(|l| l.strip_prefix("* SEARCH"))
            .flat_map(|r| {
                r.split_whitespace()
                    .filter_map(|n| n.parse().ok())
                    .collect::<Vec<_>>()
            })
            .collect();
        v.sort_unstable();
        v
    }

    /// Ends the session.
    pub async fn logout(mut self) {
        self.cmd("LOGOUT").await;
    }
}

/// A small RFC 5322 message for seeding.
pub fn message(n: u32, subject: &str) -> Vec<u8> {
    format!(
        "From: Alice <alice@example.org>\r\nTo: bob@example.com\r\nSubject: {subject}\r\n\
         Date: Mon, 02 Jan 2023 10:{:02}:00 +0000\r\nMessage-ID: <it-{n}@example.org>\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\r\nHello {n}\r\n",
        n % 60
    )
    .into_bytes()
}

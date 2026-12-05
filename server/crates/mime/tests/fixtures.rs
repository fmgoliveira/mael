//! Fixture corpus tests: every `.eml` parses without panicking, sanitized output is safe, and a
//! human-readable summary matches the stored snapshot (`UPDATE_SNAPSHOTS=1` rewrites them).

use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;

use mael_mime::{parse, sanitize_html, ParsedMessage, SanitizeOptions};

fn dir(sub: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(sub)
}

fn fixtures() -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<_> = fs::read_dir(dir("fixtures"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "eml"))
        .map(|p| {
            (
                p.file_stem().unwrap().to_string_lossy().into_owned(),
                fs::read(&p).unwrap(),
            )
        })
        .collect();
    out.sort();
    out
}

fn sanitized(p: &ParsedMessage) -> Option<String> {
    p.html
        .as_deref()
        .map(|h| sanitize_html(h, &SanitizeOptions { message_id: "msg1" }))
}

/// Names of all attributes appearing in tags of `html`.
fn attribute_names(html: &str) -> Vec<String> {
    let mut names = Vec::new();
    for tag in html.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        let mut chars = tag.chars().peekable();
        // Skip the tag name.
        while chars.peek().is_some_and(|c| !c.is_whitespace()) {
            chars.next();
        }
        loop {
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            let mut name = String::new();
            while chars
                .peek()
                .is_some_and(|c| !c.is_whitespace() && *c != '=')
            {
                name.push(chars.next().unwrap());
            }
            if name.is_empty() {
                break;
            }
            names.push(name.to_ascii_lowercase());
            if chars.peek() == Some(&'=') {
                chars.next();
                match chars.peek().copied() {
                    Some(q @ ('"' | '\'')) => {
                        chars.next();
                        for c in chars.by_ref() {
                            if c == q {
                                break;
                            }
                        }
                    }
                    _ => {
                        while chars.peek().is_some_and(|c| !c.is_whitespace()) {
                            chars.next();
                        }
                    }
                }
            }
        }
    }
    names
}

fn assert_safe(html: &str, context: &str) {
    let lower = html.to_ascii_lowercase();
    for bad in [
        "<script", "<iframe", "<form", "<object", "<embed", "<svg", "<math", "<base", "<meta",
        "<link", "<style",
    ] {
        assert!(
            !lower.contains(bad),
            "{context}: output contains `{bad}`:\n{html}"
        );
    }
    // Dangerous URL schemes and CSS only matter inside real tags; escaped text (`&lt;a href=...`) is inert.
    for tag in lower.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        for bad in ["javascript:", "vbscript:", "expression("] {
            assert!(
                !tag.contains(bad),
                "{context}: tag contains `{bad}`: <{tag}>\nin:\n{html}"
            );
        }
    }
    for name in attribute_names(html) {
        assert!(
            !name.starts_with("on"),
            "{context}: event handler attribute `{name}`:\n{html}"
        );
        assert!(
            name != "srcset" && name != "background" && name != "formaction",
            "{context}: attribute `{name}`"
        );
    }
    // A plain `src=` inside a tag may only point at our own inline endpoint or a small data image.
    for tag in html.split('<').skip(1) {
        let tag = tag.split('>').next().unwrap_or("");
        for part in tag.split(" src=\"").skip(1) {
            let value = part.split('"').next().unwrap_or("");
            assert!(
                value.starts_with("/api/v1/messages/") || value.starts_with("data:image/"),
                "{context}: src=`{value}`"
            );
        }
    }
}

fn summary(name: &str, p: &ParsedMessage) -> String {
    let mut s = String::new();
    let addrs = |v: &[mael_proto::Address]| {
        v.iter()
            .map(|a| match &a.name {
                Some(n) => format!("{n} <{}>", a.email),
                None => a.email.clone(),
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let h = &p.headers;
    writeln!(s, "fixture: {name}").unwrap();
    writeln!(s, "subject: {}", h.subject).unwrap();
    writeln!(s, "from: {}", addrs(&h.from)).unwrap();
    writeln!(s, "to: {}", addrs(&h.to)).unwrap();
    writeln!(s, "cc: {}", addrs(&h.cc)).unwrap();
    writeln!(s, "date_ms: {}", h.date.0).unwrap();
    writeln!(s, "message_id: {:?}", h.message_id).unwrap();
    writeln!(s, "in_reply_to: {:?}", h.in_reply_to).unwrap();
    writeln!(s, "references: {:?}", h.references).unwrap();
    writeln!(s, "list_id: {:?}", p.list_id).unwrap();
    writeln!(s, "list_unsubscribe: {:?}", p.list_unsubscribe).unwrap();
    writeln!(s, "auto_submitted: {:?}", p.auto_submitted).unwrap();
    writeln!(s, "precedence: {:?}", p.precedence).unwrap();
    writeln!(
        s,
        "has_text: {}  has_html: {}  has_calendar: {}",
        p.text.is_some(),
        p.html.is_some(),
        p.calendar.is_some()
    )
    .unwrap();
    writeln!(s, "has_attachments: {}", p.has_attachments()).unwrap();
    for a in &p.attachments {
        writeln!(
            s,
            "attachment: part={} name={:?} mime={} size={} cid={:?} inline={}",
            a.part_id, a.filename, a.mime, a.size, a.content_id, a.inline
        )
        .unwrap();
    }
    writeln!(s, "snippet: {}", p.snippet).unwrap();
    if let Some(t) = &p.text {
        writeln!(
            s,
            "text: {}",
            t.split_whitespace().collect::<Vec<_>>().join(" ")
        )
        .unwrap();
    }
    if let Some(h) = sanitized(p) {
        writeln!(s, "sanitized_html: {h}").unwrap();
    }
    s
}

#[test]
fn all_fixtures_parse_are_safe_and_match_snapshots() {
    let update = std::env::var_os("UPDATE_SNAPSHOTS").is_some();
    let fixtures = fixtures();
    assert!(fixtures.len() >= 10, "fixture corpus went missing");
    for (name, raw) in fixtures {
        let p = parse(&raw);
        if let Some(html) = sanitized(&p) {
            assert_safe(&html, &name);
        }
        let got = summary(&name, &p);
        let path = dir("snapshots").join(format!("{name}.txt"));
        if update {
            fs::write(&path, &got).unwrap();
            continue;
        }
        let want = fs::read_to_string(&path).unwrap_or_else(|_| {
            panic!(
                "missing snapshot {}; run with UPDATE_SNAPSHOTS=1",
                path.display()
            )
        });
        assert_eq!(
            got, want,
            "snapshot mismatch for {name} (UPDATE_SNAPSHOTS=1 to accept)"
        );
    }
}

fn get(name: &str) -> ParsedMessage {
    parse(&fs::read(dir("fixtures").join(format!("{name}.eml"))).unwrap())
}

#[test]
fn snippets_exclude_quoted_replies() {
    assert_eq!(get("gmail_reply").snippet, "Sounds great, see you at noon!");
    assert_eq!(
        get("outlook_reply").snippet,
        "Works for me, let's go with Thursday."
    );
    assert_eq!(get("base64_utf8_ptbr").snippet, "Combinado, às 20h então!");
}

#[test]
fn html_only_snippets_also_drop_quotes() {
    let raw = b"From: a@x.com\r\nSubject: s\r\nContent-Type: text/html\r\n\r\n<div>Thanks!</div><div class=\"gmail_quote\"><div class=\"gmail_attr\">On Tue, Dec 3, 2024 at 11:00 AM Me &lt;me@example.com&gt; wrote:<br></div><blockquote>old</blockquote></div>";
    assert_eq!(parse(raw).snippet, "Thanks!");
}

#[test]
fn headers_are_decoded() {
    let n = get("newsletter");
    assert_eq!(n.headers.subject, "🚀 Your weekly digest");
    assert_eq!(
        n.headers.message_id.as_deref(),
        Some("digest-42@mail.acme.example")
    );
    assert!(n
        .list_unsubscribe
        .as_deref()
        .unwrap()
        .contains("https://acme.example/unsub"));
    assert_eq!(n.precedence.as_deref(), Some("bulk"));
    assert!(n.list_id.is_some());

    let a = get("apple_mail");
    assert_eq!(a.headers.from[0].name.as_deref(), Some("José Silva"));
    assert_eq!(a.headers.to.len(), 2);
    assert_eq!(a.headers.cc[0].email, "carol@example.com");

    let o = get("outlook_reply");
    assert_eq!(
        o.headers.in_reply_to.as_deref(),
        Some("orig-77@example.com")
    );
    assert_eq!(o.headers.references, ["orig-77@example.com"]);
    assert_eq!(get("gmail_reply").headers.references.len(), 2);

    assert_eq!(
        get("auto_generated").auto_submitted.as_deref(),
        Some("auto-replied")
    );
}

#[test]
fn attachments_and_inline_images() {
    let a = get("apple_mail");
    assert!(a.has_attachments());
    let pdf = a
        .attachments
        .iter()
        .find(|x| x.mime == "application/pdf")
        .unwrap();
    assert_eq!(pdf.filename.as_deref(), Some("Contract.pdf"));
    assert!(!pdf.inline && pdf.size > 0 && pdf.data.starts_with(b"%PDF"));
    let logo = a
        .attachments
        .iter()
        .find(|x| x.mime == "image/png")
        .unwrap();
    assert!(logo.inline);
    assert_eq!(logo.content_id.as_deref(), Some("logo123@icloud.example"));
    assert!(logo.data.starts_with(&[0x89, b'P', b'N', b'G']));
    let html = sanitized(&a).unwrap();
    assert!(
        html.contains("/api/v1/messages/msg1/inline/logo123@icloud.example"),
        "{html}"
    );
    assert!(html.contains("café"), "{html}");
}

#[test]
fn inline_only_image_is_not_a_paperclip() {
    let raw = b"From: a@x.com\r\nSubject: s\r\nMIME-Version: 1.0\r\nContent-Type: multipart/related; boundary=r\r\n\r\n--r\r\nContent-Type: text/html\r\n\r\n<img src=\"cid:a@b\">\r\n--r\r\nContent-Type: image/gif\r\nContent-ID: <a@b>\r\nContent-Transfer-Encoding: base64\r\n\r\nR0lGODlhAQABAAAAACw=\r\n--r--\r\n";
    let p = parse(raw);
    assert_eq!(p.attachments.len(), 1);
    assert!(!p.has_attachments());
}

#[test]
fn calendar_invites_are_detected() {
    let c = get("calendar_invite");
    assert!(c.calendar.as_deref().unwrap().contains("SUMMARY:Sync"));
    assert!(!c.text.as_deref().unwrap().contains("BEGIN:VCALENDAR"));
    assert!(get("newsletter").calendar.is_none());
}

#[test]
fn newsletter_html_is_defused() {
    let html = sanitized(&get("newsletter")).unwrap();
    assert!(
        html.contains("data-mael-src=\"https://track.acme.example/open.gif?id=123\""),
        "{html}"
    );
    assert!(
        html.contains("data-mael-src=\"https://cdn.acme.example/hero.jpg\""),
        "{html}"
    );
    assert!(
        !html.contains("evil.example") && !html.contains("bg.png"),
        "{html}"
    );
    assert!(html.contains("Your weekly digest"));
}

#[test]
fn bad_charsets_still_yield_readable_text() {
    let l = get("broken_charset_latin1");
    assert_eq!(l.headers.subject, "Café crème");
    assert!(l
        .text
        .as_deref()
        .unwrap()
        .contains("Café crème à la française"));
    assert_eq!(l.headers.from[0].name.as_deref(), Some("André"));
    let u = get("broken_charset_unknown");
    assert!(
        u.text.as_deref().unwrap().contains("broken"),
        "{:?}",
        u.text
    );
    assert!(u.snippet.contains("readable text"));
}

#[test]
fn degenerate_messages_do_not_panic() {
    let m = get("minimal_no_mime");
    assert_eq!(m.headers.message_id, None);
    assert!(m.text.as_deref().unwrap().contains("Just a body"));
    let b = get("broken_boundary");
    assert!(b.text.is_some() || b.html.is_some());
    for junk in [
        &b""[..],
        b"\n\n\n",
        b"not an email at all",
        b"From:",
        &[0u8; 64],
        &[0xffu8; 64],
    ] {
        let _ = parse(junk);
    }
}

#[test]
fn hostile_html_is_neutralized() {
    let p = get("hostile_html");
    let html = sanitized(&p).unwrap();
    assert_safe(&html, "hostile_html");
    assert!(html.contains("Invoice total"));
    assert!(!html.contains("evil.example"), "{html}");
}

/// Tiny deterministic generator so the fuzz-style tests need no extra dependency.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() as usize) % n.max(1)
    }
}

#[test]
fn random_bytes_and_mutated_fixtures_never_panic() {
    let mut rng = Lcg(0xDEAD_BEEF);
    for _ in 0..300 {
        let len = rng.below(2048);
        let bytes: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        let p = parse(&bytes);
        if let Some(h) = &p.html {
            let _ = sanitize_html(h, &SanitizeOptions { message_id: "m" });
        }
    }
    for (name, raw) in fixtures() {
        for _ in 0..40 {
            let mut m = raw.clone();
            for _ in 0..1 + rng.below(8) {
                let i = rng.below(m.len());
                match rng.below(3) {
                    0 => m[i] = rng.next() as u8,
                    1 => {
                        m.remove(i);
                    }
                    _ => m.truncate(i.max(1)),
                }
                if m.is_empty() {
                    break;
                }
            }
            let p = parse(&m);
            if let Some(h) = sanitized(&p) {
                assert_safe(&h, &format!("mutated {name}"));
            }
        }
    }
}

#[test]
fn random_html_soup_is_always_safe() {
    let pieces = [
        "<script>",
        "</script>",
        "<img src=x onerror=a()>",
        "<a href='javascript:a()'>",
        "<a href=\"JaVa\tScRiPt:a()\">",
        "<svg/onload=a()>",
        "<iframe src=//e>",
        "<style>@import 'x'</style>",
        "<div style=\"background:url(x)\">",
        "</div>",
        "<p onclick=a()>",
        "text",
        "&lt;",
        "<",
        ">",
        "\"",
        "'",
        "<!--",
        "-->",
        "<![CDATA[",
        "<form action=x>",
        "<input onfocus=a()>",
        "<math>",
        "<table><tr><td onmouseover=a()>",
        "<object data=x>",
        "<base href=//e>",
        "<img src=\"cid:x\">",
        "<img src=\"http://e/p.gif\">",
        "<noscript>",
        "<template>",
        "<xmp>",
        "<plaintext>",
        "<a href=\"data:text/html,x\">",
    ];
    let mut rng = Lcg(42);
    for i in 0..500 {
        let mut s = String::new();
        for _ in 0..1 + rng.below(30) {
            s.push_str(pieces[rng.below(pieces.len())]);
        }
        let out = sanitize_html(&s, &SanitizeOptions { message_id: "m" });
        assert_safe(&out, &format!("soup #{i} from {s:?}"));
    }
}

//! Acceptance numbers from the issue: 100k messages, p95 < 150 ms, index < 25% of the text.
//!
//! Slow, so ignored by default:
//! `cargo test --release -p mael-search --test perf -- --ignored --nocapture`

use std::time::Instant;

use mael_search::query::parse;
use mael_search::{DocInput, SearchIndex};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn word(i: u64) -> String {
    // Pronounceable pseudo-words so tokenisation behaves like real text.
    const C: &[u8] = b"bcdfghjklmnprstvwz";
    const V: &[u8] = b"aeiou";
    let mut n = i + 1;
    let mut s = String::new();
    while n > 0 {
        s.push(C[(n % 18) as usize] as char);
        n /= 18;
        s.push(V[(n % 5) as usize] as char);
        n /= 5;
    }
    s
}

fn dir_size(p: &std::path::Path) -> u64 {
    std::fs::read_dir(p)
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.metadata().map(|m| m.len()).unwrap_or(0))
        .sum()
}

#[test]
#[ignore]
fn hundred_thousand_messages() {
    let dir = tempfile::tempdir().unwrap();
    let ix = SearchIndex::open(dir.path()).unwrap();
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let people: Vec<String> = (0..400)
        .map(|i| format!("{} {}@{}.test", word(i), word(i + 7), word(i % 40)))
        .collect();
    let mut text_bytes = 0usize;
    // Mail threads quote what came before, so replies repeat the earlier text: threads of three
    // messages, each reply carrying the previous body. This is what real mailboxes look like.
    let mut previous = String::new();
    let started = Instant::now();
    for chunk in 0..100 {
        let docs: Vec<DocInput> = (0..1000)
            .map(|j| {
                let n = chunk * 1000 + j;
                // Zipf-like: low word ranks are far more frequent.
                let mut body = String::new();
                let reply = n % 3 != 0;
                for _ in 0..110 {
                    let r = rng.next() % 1_000_000;
                    let rank = ((r * r) / 1_000_000 / 40) % 30_000;
                    body.push_str(&word(rank));
                    body.push(' ');
                }
                if reply {
                    body.push_str("\n> ");
                    body.push_str(&previous.replace('\n', "\n> "));
                }
                previous = body.clone();
                let indexed = mael_search::indexable_body(&body);
                let subject = format!(
                    "{} {} {}",
                    word(rng.next() % 3000),
                    word(rng.next() % 3000),
                    n
                );
                let from = people[(rng.next() % 400) as usize].clone();
                text_bytes += body.len() + subject.len() + from.len();
                DocInput {
                    user_id: "u1".into(),
                    id: format!("m{n}"),
                    thread_id: format!("t{}", n / 3),
                    account_keys: vec!["a1".into()],
                    boxes: vec!["inbox".into()],
                    category: "people".into(),
                    flags: vec![if n % 4 == 0 { "unread" } else { "read" }.into()],
                    from,
                    to: "me@example.test".into(),
                    subject,
                    body: indexed,
                    date: 1_700_000_000_000 + i64::from(n) * 60_000,
                    ..Default::default()
                }
            })
            .collect();
        ix.upsert(&docs).unwrap();
        ix.commit().unwrap();
    }
    let build = started.elapsed();
    ix.optimize().unwrap();
    let size = dir_size(dir.path());
    println!(
        "indexed {} messages in {build:?}; text {:.1} MB, index {:.1} MB ({:.0}%)",
        ix.len(),
        text_bytes as f64 / 1e6,
        size as f64 / 1e6,
        100.0 * size as f64 / text_bytes as f64
    );
    let mut by_ext: std::collections::BTreeMap<String, u64> = Default::default();
    for e in std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
    {
        let ext = e
            .path()
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("-")
            .to_owned();
        *by_ext.entry(ext).or_default() += e.metadata().map(|m| m.len()).unwrap_or(0);
    }
    println!("index files by kind (bytes): {by_ext:?}");
    assert!(
        size * 4 < text_bytes as u64,
        "index must stay under 25% of the text"
    );

    let queries = [
        "baba",
        "bobo dede",
        "\"baba bobo\"",
        "from:baba",
        "is:unread baba",
        "subject:dede",
        "after:2024-01-01 baba",
        "nonexistentword",
        "from:baba -is:unread",
        "kizu lofe",
    ];
    let mut times: Vec<f64> = Vec::new();
    for round in 0..30 {
        for q in &queries {
            let parsed = parse(q);
            let t = Instant::now();
            let page = ix.search_threads("u1", &parsed, 0, 30).unwrap();
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            if round > 0 {
                times.push(ms);
            }
            std::hint::black_box(page);
        }
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: f64| times[((times.len() as f64 * q) as usize).min(times.len() - 1)];
    println!(
        "search ms: p50 {:.1}, p95 {:.1}, max {:.1}",
        p(0.5),
        p(0.95),
        p(1.0)
    );
    assert!(p(0.95) < 150.0);
}

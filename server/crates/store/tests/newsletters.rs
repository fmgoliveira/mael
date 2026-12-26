//! The newsletter aggregate on a large mailbox (issue #117: under 300 ms on 100k messages).
//!
//! The timing test is `#[ignore]`d because debug builds are several times slower than the
//! release server; run it with `cargo test -p mael-store --release --test newsletters -- --ignored --nocapture`.

use std::time::Instant;

use mael_store::senders::{newsletter_senders, NewsletterQuery};
use mael_store::Store;

async fn seeded(messages: i64, senders: i64) -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    let mut tx = store.begin().await.unwrap();
    // One thread per 4 messages, a quarter of them newsletters, spread over `senders` addresses.
    let threads = messages / 4;
    mael_store::sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
         INSERT INTO thread (id, user_id, account_id, subject, last_date, category)
         SELECT 't' || i, 'u1', 'a1', 'subject ' || i, i,
                CASE WHEN i % 4 = 0 THEN 'newsletters' ELSE 'people' END FROM n",
    )
    .bind(threads)
    .execute(&mut *tx)
    .await
    .unwrap();
    mael_store::sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?1)
         INSERT INTO message (id, user_id, account_id, thread_id, from_addrs, date, seen)
         SELECT 'm' || i, 'u1', 'a1', 't' || (1 + (i - 1) / 4),
                '[{\"name\":\"Sender ' || (i % ?2) || '\",\"email\":\"s' || (i % ?2) || '@list.example\"}]',
                1700000000000 + i * 1000, i % 3 = 0
         FROM n",
    )
    .bind(messages)
    .bind(senders)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    (dir, store)
}

#[tokio::test]
async fn the_aggregate_counts_only_newsletter_conversations() {
    let (_dir, store) = seeded(400, 8).await;
    let mut conn = store.pool().acquire().await.unwrap();
    let rows = newsletter_senders(&mut conn, "u1", &NewsletterQuery::default())
        .await
        .unwrap();
    // 100 conversations are newsletters, 4 messages each.
    assert_eq!(rows.iter().map(|r| r.received).sum::<i64>(), 100);
    assert!(rows.iter().all(|r| r.read <= r.received));
    let other = newsletter_senders(&mut conn, "someone-else", &NewsletterQuery::default())
        .await
        .unwrap();
    assert!(other.is_empty());
}

#[tokio::test]
#[ignore = "timing: run in release mode (see the module docs)"]
async fn the_aggregate_over_100k_messages_takes_under_300_ms() {
    let (_dir, store) = seeded(100_000, 600).await;
    let mut conn = store.pool().acquire().await.unwrap();
    let mut best = u128::MAX;
    for _ in 0..5 {
        let start = Instant::now();
        let rows = newsletter_senders(&mut conn, "u1", &NewsletterQuery::default())
            .await
            .unwrap();
        best = best.min(start.elapsed().as_millis());
        // A quarter of the 25000 conversations are newsletters, 4 messages each.
        assert_eq!(rows.iter().map(|r| r.received).sum::<i64>(), 25_000);
    }
    println!("newsletter aggregate on 100000 messages: best of 5 = {best} ms");
    assert!(best < 300, "took {best} ms");
}

//! Bundles: Receipts, Deliveries and Code & dev (issue #116).
//!
//! A bundle is a refinement of the `notifications` Smart Inbox category: repetitive automated
//! mail that clients collapse into one row once two or more conversations share a bundle. The
//! rules are a pure function over the same [`Signals`] the categorizer reads. The lists are
//! plain data so they are easy to extend. Bundling is local: the provider never sees it.

use mael_proto::{Bundle, BundleChoice, Category};
use mael_store::senders::{bundle_override, set_bundle_override};
use mael_store::sqlx::{self, SqliteConnection};
use mael_store::threads::{get_thread, list_unbundled, reset_bundle, set_bundle};
use mael_store::{Store, StoreError};

use crate::categorize::Signals;

/// Senders (domain or subdomain) of code and developer notifications.
const DEV_DOMAINS: &[&str] = &[
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "vercel.com",
    "netlify.com",
    "npmjs.com",
    "sentry.io",
    "circleci.com",
    "docker.com",
    "crates.io",
    "pypi.org",
    "readthedocs.org",
    "render.com",
    "fly.io",
];

/// Carriers and delivery services.
const CARRIER_DOMAINS: &[&str] = &[
    "dhl.com",
    "dhl.de",
    "ups.com",
    "fedex.com",
    "ctt.pt",
    "usps.com",
    "dpd.com",
    "dpd.de",
    "gls-group.eu",
    "gls-group.com",
    "royalmail.com",
    "correos.es",
    "seur.com",
    "tnt.com",
    "parcelforce.com",
    "evri.com",
    "yodel.co.uk",
    "17track.net",
    "aftership.com",
];

/// Services that send bills and receipts.
const BILLING_DOMAINS: &[&str] = &[
    "stripe.com",
    "paypal.com",
    "paddle.com",
    "fastspring.com",
    "gumroad.com",
    "lemonsqueezy.com",
    "receipts.uber.com",
    "apple.com",
];

/// Local parts that mean "a receipt".
const BILLING_LOCALS: &[&str] = &[
    "receipt", "receipts", "invoice", "invoices", "billing", "fatura", "faturas", "recibo",
    "recibos",
];

/// Subject words, lower case.
const RECEIPT_SUBJECTS: &[&str] = &[
    "receipt",
    "invoice",
    "order confirmation",
    "your payment",
    "payment received",
    "fatura",
    "recibo",
    "pagamento",
];
const DELIVERY_SUBJECTS: &[&str] = &[
    "shipped",
    "out for delivery",
    "tracking",
    "delivered",
    "encomenda",
    "entrega",
];

/// The bundle of a conversation from its first message, or `None`. `choice` is the sender
/// override the user set: `"none"` never bundles, a bundle name always uses that bundle.
pub fn bundle_of(signals: &Signals, choice: Option<&str>) -> Option<Bundle> {
    match choice {
        Some("none") => return None,
        Some("receipts") => return Some(Bundle::Receipts),
        Some("deliveries") => return Some(Bundle::Deliveries),
        Some("dev") => return Some(Bundle::Dev),
        _ => {}
    }
    let (local, domain) = signals.from.rsplit_once('@')?;
    let subject = signals.subject.to_lowercase();
    let from_domain = |list: &[&str]| {
        list.iter()
            .any(|d| domain == *d || domain.ends_with(&format!(".{d}")))
    };
    let subject_has = |list: &[&str]| list.iter().any(|w| subject.contains(w));
    if from_domain(DEV_DOMAINS) {
        return Some(Bundle::Dev);
    }
    if from_domain(CARRIER_DOMAINS) || subject_has(DELIVERY_SUBJECTS) {
        return Some(Bundle::Deliveries);
    }
    if from_domain(BILLING_DOMAINS)
        || BILLING_LOCALS.contains(&local)
        || subject_has(RECEIPT_SUBJECTS)
    {
        return Some(Bundle::Receipts);
    }
    None
}

/// The stored name of a choice for `sender_policy.bundle` (`None`: automatic).
fn choice_name(choice: BundleChoice) -> Option<&'static str> {
    match choice {
        BundleChoice::Auto => None,
        BundleChoice::Never => Some("none"),
        BundleChoice::Receipts => Some("receipts"),
        BundleChoice::Deliveries => Some("deliveries"),
        BundleChoice::Dev => Some("dev"),
    }
}

/// First address of a `from_addrs` JSON column, lower case.
fn first_email(from_addrs: &str) -> String {
    serde_json::from_str::<Vec<mael_proto::Address>>(from_addrs)
        .ok()
        .and_then(|v| v.into_iter().next())
        .map(|a| a.email.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Works out and stores the bundle of one conversation. Conversations outside Notifications
/// never have one.
pub async fn assign(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
    from: &str,
    subject: &str,
) -> Result<(), StoreError> {
    let Some(thread) = get_thread(conn, thread_id).await? else {
        return Ok(());
    };
    if thread.category != Category::Notifications {
        reset_bundle(conn, user_id, thread_id).await?;
        return Ok(());
    }
    let signals = Signals {
        from: from.to_owned(),
        subject: subject.to_owned(),
        ..Signals::default()
    };
    let choice = bundle_override(conn, user_id, from).await?;
    set_bundle(
        conn,
        user_id,
        thread_id,
        bundle_of(&signals, choice.as_deref()),
    )
    .await?;
    Ok(())
}

/// [`assign`] for a conversation whose first message is looked up here.
pub async fn assign_thread(
    conn: &mut SqliteConnection,
    user_id: &str,
    thread_id: &str,
) -> Result<(), StoreError> {
    let Some(t) = get_thread(conn, thread_id).await? else {
        return Ok(());
    };
    let from_addrs: Option<String> = sqlx::query_scalar(
        "SELECT from_addrs FROM message WHERE thread_id = ?1 AND deleted = 0 ORDER BY date LIMIT 1",
    )
    .bind(thread_id)
    .fetch_optional(&mut *conn)
    .await?;
    let from = first_email(&from_addrs.unwrap_or_default());
    assign(conn, user_id, thread_id, &from, &t.subject).await
}

/// Stores the user's decision for a sender and re-evaluates that sender's recent conversations.
pub async fn set_sender_bundle(
    conn: &mut SqliteConnection,
    user_id: &str,
    email: &str,
    choice: BundleChoice,
) -> Result<(), StoreError> {
    set_bundle_override(conn, user_id, email, choice_name(choice)).await?;
    let ids = mael_store::senders::threads_from_sender(conn, user_id, email, 500).await?;
    for id in ids {
        let Some(t) = get_thread(conn, &id).await? else {
            continue;
        };
        if t.category == Category::Notifications {
            assign(conn, user_id, &id, &email.to_ascii_lowercase(), &t.subject).await?;
        }
    }
    Ok(())
}

/// Works out the bundle of conversations that predate bundles, in small batches. Returns how
/// many were evaluated. Run it in the background after start-up.
pub async fn assign_existing(store: &Store) -> Result<usize, StoreError> {
    const BATCH: i64 = 200;
    let mut total = 0;
    loop {
        let rows = {
            let mut conn = store.pool().acquire().await?;
            list_unbundled(&mut conn, BATCH).await?
        };
        if rows.is_empty() {
            break;
        }
        total += rows.len();
        let mut tx = store.begin().await?;
        for (id, user_id, from_addrs, subject) in rows {
            assign(&mut tx, &user_id, &id, &first_email(&from_addrs), &subject).await?;
        }
        tx.commit().await?;
        tokio::task::yield_now().await;
    }
    if total > 0 {
        store.announce().await;
    }
    Ok(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(from: &str, subject: &str, choice: Option<&str>) -> Option<Bundle> {
        let s = Signals {
            from: from.into(),
            subject: subject.into(),
            ..Signals::default()
        };
        bundle_of(&s, choice)
    }

    #[test]
    fn mail_lands_in_the_right_bundle() {
        use Bundle::*;
        let cases: &[(&str, &str, Option<Bundle>)] = &[
            ("notifications@github.com", "[repo] PR merged", Some(Dev)),
            ("noreply@mail.vercel.com", "Deployment ready", Some(Dev)),
            ("alerts@sentry.io", "New issue", Some(Dev)),
            ("noreply@dhl.com", "Your parcel", Some(Deliveries)),
            (
                "shop@example.com",
                "Your order has shipped",
                Some(Deliveries),
            ),
            ("loja@example.pt", "A sua encomenda", Some(Deliveries)),
            (
                "shop@example.com",
                "Out for delivery today",
                Some(Deliveries),
            ),
            ("billing@example.com", "Thanks", Some(Receipts)),
            (
                "noreply@example.com",
                "Your receipt from Example",
                Some(Receipts),
            ),
            ("noreply@example.com", "Fatura FT 2027/12", Some(Receipts)),
            ("service@paypal.com", "Hello", Some(Receipts)),
            (
                "noreply@example.com",
                "Order confirmation #123",
                Some(Receipts),
            ),
            ("noreply@example.com", "Security alert", None),
            ("friend@example.com", "Dinner on Friday?", None),
            ("", "Your receipt", None),
        ];
        for (from, subject, want) in cases {
            assert_eq!(of(from, subject, None), *want, "{from} / {subject}");
        }
    }

    #[test]
    fn a_carrier_beats_a_receipt_word() {
        assert_eq!(
            of("noreply@ups.com", "Your invoice is attached", None),
            Some(Bundle::Deliveries)
        );
    }

    #[test]
    fn a_lookalike_domain_is_not_a_notifier() {
        assert_eq!(of("x@notgithub.com", "hello", None), None);
        assert_eq!(of("x@github.com.evil.example", "hello", None), None);
    }

    #[test]
    fn the_senders_choice_wins() {
        assert_eq!(of("x@github.com", "hi", Some("none")), None);
        assert_eq!(
            of("x@example.com", "hi", Some("receipts")),
            Some(Bundle::Receipts)
        );
        assert_eq!(
            of("x@github.com", "hi", Some("deliveries")),
            Some(Bundle::Deliveries)
        );
    }
}

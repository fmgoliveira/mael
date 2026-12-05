//! The shared adapter conformance suite against the fake Gmail API.

mod support;

use async_trait::async_trait;
use mael_core::oauth::{
    ClientCredentials, Endpoints as OAuthEndpoints, OAuthClient, OAuthProvider, RefreshTokenStore,
    TokenSource,
};
use mael_gmail::{Client, Endpoints, GmailAdapter, Tuning};
use mael_sync::conformance::{run_all, ConformanceHarness, SeedMessage};
use support::{adapter_for, fast, Fake};

struct GmailHarness {
    fake: Fake,
    adapter: GmailAdapter,
}

#[async_trait]
impl ConformanceHarness for GmailHarness {
    type Adapter = GmailAdapter;

    async fn setup(seed: &[SeedMessage]) -> Self {
        let fake = Fake::default();
        for s in seed {
            let labels: &[&str] = if s.seen {
                &["INBOX"]
            } else {
                &["INBOX", "UNREAD"]
            };
            fake.add(labels, &s.raw);
        }
        let adapter = adapter_for(&fake, fast()).await;
        Self { fake, adapter }
    }

    fn adapter(&mut self) -> &mut GmailAdapter {
        &mut self.adapter
    }

    fn sent_mailbox(&self) -> String {
        "SENT".into()
    }

    async fn external_append(&mut self, mailbox: &str, raw: &[u8], seen: bool) -> String {
        let labels: Vec<&str> = if seen {
            vec![mailbox]
        } else {
            vec![mailbox, "UNREAD"]
        };
        self.fake.add(&labels, raw)
    }

    async fn external_set_seen(&mut self, _mailbox: &str, remote_id: &str, seen: bool) {
        if seen {
            self.fake.change_labels(remote_id, &[], &["UNREAD"]);
        } else {
            self.fake.change_labels(remote_id, &["UNREAD"], &[]);
        }
    }

    async fn external_expunge(&mut self, _mailbox: &str, remote_id: &str) {
        self.fake.delete(remote_id);
    }

    async fn invalidate_cursors(&mut self, _mailbox: &str) -> bool {
        self.fake.expire_history();
        true
    }

    fn can_send(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn gmail_adapter_passes_the_conformance_suite() {
    run_all::<GmailHarness>().await;
}

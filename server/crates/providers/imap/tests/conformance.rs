//! The IMAP adapter against GreenMail: the shared provider conformance suite.
#![cfg(feature = "imap-it")]

mod support;

use async_trait::async_trait;
use mael_imap::{ImapAdapter, ImapConfig};
use mael_proto::ConnectionSecurity;
use mael_sync::conformance::{run_all, ConformanceHarness, SeedMessage};
use support::{TestServer, TestUser};

pub fn config_for(user: &TestUser) -> ImapConfig {
    ImapConfig {
        host: user.server.host.clone(),
        port: user.server.imap_port,
        security: ConnectionSecurity::Plain,
        smtp_host: user.server.host.clone(),
        smtp_port: user.server.smtp_port,
        smtp_security: ConnectionSecurity::Plain,
        username: user.login.clone(),
        password: user.password.clone(),
    }
}

struct ImapHarness {
    user: TestUser,
    adapter: ImapAdapter,
}

impl ImapHarness {
    async fn with_selected<R>(
        &self,
        mailbox: &str,
        f: impl AsyncFnOnce(&mut support::Imap) -> R,
    ) -> R {
        let mut c = self.user.imap().await;
        c.select(mailbox).await;
        let r = f(&mut c).await;
        c.logout().await;
        r
    }
}

#[async_trait]
impl ConformanceHarness for ImapHarness {
    type Adapter = ImapAdapter;

    async fn setup(seed: &[SeedMessage]) -> Self {
        let server = TestServer::connect().await.expect("server reachable");
        let user = server.new_user();
        let msgs: Vec<(&[u8], bool)> = seed.iter().map(|m| (m.raw.as_slice(), m.seen)).collect();
        user.seed("INBOX", &msgs).await;
        user.seed("Sent", &[]).await;
        let adapter = ImapAdapter::new(config_for(&user));
        Self { user, adapter }
    }

    fn adapter(&mut self) -> &mut ImapAdapter {
        &mut self.adapter
    }

    async fn external_append(&mut self, mailbox: &str, raw: &[u8], seen: bool) -> String {
        let mut c = self.user.imap().await;
        c.append(mailbox, raw, seen).await;
        c.select(mailbox).await;
        let uid = *c.uids().await.last().expect("a uid");
        c.logout().await;
        uid.to_string()
    }

    async fn external_set_seen(&mut self, mailbox: &str, remote_id: &str, seen: bool) {
        let sign = if seen { "+" } else { "-" };
        self.with_selected(mailbox, async |c| {
            c.ok(&format!(
                "UID STORE {remote_id} {sign}FLAGS.SILENT (\\Seen)"
            ))
            .await;
        })
        .await;
    }

    fn can_send(&self) -> bool {
        true
    }

    async fn external_expunge(&mut self, mailbox: &str, remote_id: &str) {
        self.with_selected(mailbox, async |c| {
            c.ok(&format!("UID STORE {remote_id} +FLAGS.SILENT (\\Deleted)"))
                .await;
            c.ok("EXPUNGE").await;
        })
        .await;
    }
}

#[tokio::test]
async fn imap_adapter_passes_the_conformance_suite() {
    if TestServer::connect().await.is_none() {
        return;
    }
    run_all::<ImapHarness>().await;
}

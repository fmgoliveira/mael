//! The in-memory adapter must pass the shared provider conformance suite.

use async_trait::async_trait;
use mael_sync::conformance::{run_all, ConformanceHarness, SeedMessage};
use mael_sync::fake::{FakeAdapter, FakeServer};

struct FakeHarness {
    server: FakeServer,
    adapter: FakeAdapter,
}

#[async_trait]
impl ConformanceHarness for FakeHarness {
    type Adapter = FakeAdapter;

    async fn setup(seed: &[SeedMessage]) -> Self {
        let server = FakeServer::new();
        for m in seed {
            server.add_message("INBOX", &m.raw, m.seen);
        }
        let adapter = server.adapter();
        Self { server, adapter }
    }

    fn adapter(&mut self) -> &mut FakeAdapter {
        &mut self.adapter
    }

    async fn external_append(&mut self, mailbox: &str, raw: &[u8], seen: bool) -> String {
        self.server.add_message(mailbox, raw, seen)
    }

    async fn external_set_seen(&mut self, mailbox: &str, remote_id: &str, seen: bool) {
        self.server.set_seen(mailbox, remote_id, seen);
    }

    async fn external_expunge(&mut self, mailbox: &str, remote_id: &str) {
        self.server.expunge(mailbox, remote_id);
    }

    async fn invalidate_cursors(&mut self, mailbox: &str) -> bool {
        self.server.invalidate(mailbox);
        true
    }

    fn can_send(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn fake_adapter_passes_the_conformance_suite() {
    run_all::<FakeHarness>().await;
}

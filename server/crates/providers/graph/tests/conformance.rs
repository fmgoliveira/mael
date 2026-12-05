//! The shared adapter conformance suite against the fake Graph API.

mod support;

use async_trait::async_trait;
use mael_graph::GraphAdapter;
use mael_sync::conformance::{run_all, ConformanceHarness, SeedMessage};
use support::{adapter_for, fast, Fake};

struct GraphHarness {
    fake: Fake,
    adapter: GraphAdapter,
}

#[async_trait]
impl ConformanceHarness for GraphHarness {
    type Adapter = GraphAdapter;

    async fn setup(seed: &[SeedMessage]) -> Self {
        let fake = Fake::default();
        for s in seed {
            fake.add("inbox", &s.raw, s.seen);
        }
        let adapter = adapter_for(&fake, fast()).await;
        Self { fake, adapter }
    }

    fn adapter(&mut self) -> &mut GraphAdapter {
        &mut self.adapter
    }

    fn sent_mailbox(&self) -> String {
        self.fake.folder_id("sentitems")
    }

    async fn external_append(&mut self, mailbox: &str, raw: &[u8], seen: bool) -> String {
        self.fake.add(mailbox, raw, seen)
    }

    async fn external_set_seen(&mut self, _mailbox: &str, remote_id: &str, seen: bool) {
        self.fake.set_read(remote_id, seen);
    }

    async fn external_expunge(&mut self, _mailbox: &str, remote_id: &str) {
        self.fake.delete(remote_id);
    }

    async fn invalidate_cursors(&mut self, _mailbox: &str) -> bool {
        self.fake.expire_deltas();
        true
    }

    fn can_send(&self) -> bool {
        true
    }
}

#[tokio::test]
async fn graph_adapter_passes_the_conformance_suite() {
    run_all::<GraphHarness>().await;
}

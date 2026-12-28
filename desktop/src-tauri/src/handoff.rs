//! Things for the page that may arrive while it is not there (links, toast buttons): they wait
//! until the page says it is listening, and flow live after that. When the page is destroyed the
//! queue is reset, so anything that arrives meanwhile waits for the next page.

use std::sync::Mutex;

struct Inner<T> {
    ready: bool,
    pending: Vec<T>,
}

/// A queue with a "page is listening" flag.
pub struct Handoff<T>(Mutex<Inner<T>>);

impl<T> Default for Handoff<T> {
    fn default() -> Self {
        Self(Mutex::new(Inner {
            ready: false,
            pending: Vec::new(),
        }))
    }
}

impl<T: Clone> Handoff<T> {
    /// What to do with an item now: `true` = send it to the page, `false` = it was queued.
    pub fn offer(&self, item: &T) -> bool {
        let mut q = self.0.lock().expect("lock");
        if q.ready {
            true
        } else {
            q.pending.push(item.clone());
            false
        }
    }

    /// The page is listening: hand over what waited and send the rest live from now on.
    pub fn take_pending(&self) -> Vec<T> {
        let mut q = self.0.lock().expect("lock");
        q.ready = true;
        std::mem::take(&mut q.pending)
    }

    /// The page is gone: queue again until the next one listens.
    pub fn reset(&self) {
        self.0.lock().expect("lock").ready = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_wait_until_the_page_listens_then_flow_live_and_wait_again_after_a_reset() {
        let q = Handoff::<String>::default();
        assert!(!q.offer(&"a".to_string()));
        assert_eq!(q.take_pending(), ["a"]);
        assert!(q.offer(&"b".to_string()));
        q.reset();
        assert!(!q.offer(&"c".to_string()));
        assert_eq!(q.take_pending(), ["c"]);
    }
}

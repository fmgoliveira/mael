use serde::{Deserialize, Serialize};
use ts_rs::TS;

macro_rules! string_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
        #[ts(export)]
        pub struct $name(pub String);

        impl $name {
            /// Wraps an opaque identifier string.
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            /// The identifier as a string slice.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

string_id!(
    /// Opaque identifier of a connected mail account.
    AccountId
);
string_id!(
    /// Opaque identifier of a send-as identity (an address an account can send from).
    IdentityId
);
string_id!(
    /// Opaque identifier of a mailbox (folder or label, hidden behind a role).
    MailboxId
);
string_id!(
    /// Opaque identifier of a conversation thread.
    ThreadId
);
string_id!(
    /// Opaque identifier of a single message.
    MessageId
);
string_id!(
    /// Opaque identifier of a draft.
    DraftId
);
string_id!(
    /// Client-generated idempotency key of one operation. Replaying the same key never applies it twice.
    OpId
);

/// Unix time in milliseconds.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS,
)]
#[ts(export)]
pub struct Timestamp(#[ts(type = "number")] pub i64);

/// Sync state: the global monotonic change counter (`modseq`) the server has reached.
/// Clients store it and pass it back as `since` to fetch only what changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct State(#[ts(type = "number")] pub u64);

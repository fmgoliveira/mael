//! Shared API types for Mael.
//!
//! Every shape that crosses the wire between the server and a client is defined here, once.
//! JSON uses `snake_case` field names. TypeScript definitions are generated into
//! `web/src/lib/proto/` by `cargo test -p mael-proto`; CI fails if they are stale.
//! Doc comments on types and fields are copied into the generated TypeScript.
//!
//! See `docs/PLAN.md` §4.2 (data model) and §4.3 (sync protocol).

mod auth;
mod calendar;
mod cleanup;
mod health;
mod ids;
mod library;
mod mail;
mod ops;
mod productivity;
mod read;
mod sync;

pub use auth::*;
pub use calendar::*;
pub use cleanup::*;
pub use health::*;
pub use ids::*;
pub use library::*;
pub use mail::*;
pub use ops::*;
pub use productivity::*;
pub use read::*;
pub use sync::*;

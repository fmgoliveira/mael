//! Gmail provider adapter: the Gmail REST API behind `mael_sync`'s provider interface.
//!
//! Labels become mailboxes, Done is "not in the Inbox", the cursor is a `historyId`, and
//! sending uses `messages.send` (Gmail files the copy under Sent itself).

mod adapter;
mod api;
mod calendar;
mod factory;

pub use adapter::{GmailAdapter, ALL_MAIL};
pub use api::{Client, Endpoints, Tuning};
pub use factory::GmailFactory;

//! Microsoft Graph provider adapter (Outlook.com and Microsoft 365).
//!
//! Folders are mailboxes, each folder's delta query link is its cursor, and sending uses
//! `sendMail` with a MIME body (Graph files the copy under Sent Items itself).

mod adapter;
mod api;
mod calendar;
mod factory;

pub use adapter::GraphAdapter;
pub use api::{Client, Endpoints, Tuning};
pub use factory::GraphFactory;

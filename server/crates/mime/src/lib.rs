//! MIME handling for Mael: parsing raw RFC 5322 messages into the normalized model,
//! snippet extraction, HTML sanitizing and message building.
//!
//! Mail content is untrusted. Nothing here panics on malformed input; sanitized HTML never
//! contains scripts, event handlers, forms, frames or `javascript:` URLs, and remote images
//! are neutralized so nothing loads until the client allows it.

mod build;
pub mod ical;
mod otp;
mod parse;
pub mod phishing;
mod sanitize;
mod snippet;
pub mod trackers;

pub use build::{
    build, build_draft, extract_data_images, html_to_plain, prepare_submission, BuildError,
    OutAttachment, OutgoingMessage, Submission,
};
pub use otp::extract_code;
pub use parse::{parse, ParsedAttachment, ParsedMessage};
pub use sanitize::{sanitize_html, SanitizeOptions};
pub use snippet::{html_to_text, make_snippet, strip_quoted_text, SNIPPET_LEN};

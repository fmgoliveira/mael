//! MIME handling for Mael: parsing raw RFC 5322 messages into the normalized model,
//! snippet extraction, HTML sanitizing and (later) message building.
//!
//! Mail content is untrusted. Nothing here panics on malformed input; sanitized HTML never
//! contains scripts, event handlers, forms, frames or `javascript:` URLs, and remote images
//! are neutralized so nothing loads until the client allows it.

mod parse;
mod sanitize;
mod snippet;

pub use parse::{parse, ParsedAttachment, ParsedMessage};
pub use sanitize::{sanitize_html, SanitizeOptions};
pub use snippet::{html_to_text, make_snippet, strip_quoted_text, SNIPPET_LEN};

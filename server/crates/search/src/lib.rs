//! Full-text search for Mael.
//!
//! * [`query`] is the search grammar (also used by saved views).
//! * [`SearchIndex`] is the Tantivy index and runs queries.
//! * [`indexer`] keeps the index in step with the database.

mod index;
pub mod indexer;
pub mod query;

pub use index::{
    indexable_body, DocInput, Hit, Result, SearchError, SearchIndex, ThreadPage, SCHEMA_VERSION,
};

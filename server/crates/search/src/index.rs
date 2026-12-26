//! The Tantivy index and how queries run against it.

use std::collections::HashSet;
use std::ops::Bound;
use std::path::Path;
use std::sync::{Arc, Mutex};

use tantivy::collector::TopDocs;
use tantivy::query::{
    AllQuery, BooleanQuery, Occur, PhraseQuery, Query as TQuery, RangeQuery, TermQuery,
};
use tantivy::schema::Value;
use tantivy::schema::{
    Field, IndexRecordOption, Schema, TextFieldIndexing, TextOptions, FAST, INDEXED, STORED, STRING,
};
use tantivy::{Index, IndexReader, IndexWriter, Order, ReloadPolicy, TantivyDocument, Term};

use crate::query::{Clause, Query};

/// Body text as it is indexed: quoted lines (`> ...`) are left out. They repeat text that is
/// already indexed with the message they quote, and would multiply the index in long threads.
pub fn indexable_body(body: &str) -> String {
    body.lines()
        .filter(|l| !l.trim_start().starts_with('>'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Schema version recorded next to the index; a different one forces a rebuild.
pub const SCHEMA_VERSION: u32 = 2;

/// Errors from the index.
#[derive(Debug, thiserror::Error)]
pub enum SearchError {
    /// Tantivy failed.
    #[error("index error: {0}")]
    Index(String),
    /// Reading mail from the database failed.
    #[error("database error: {0}")]
    Store(String),
}

impl From<tantivy::TantivyError> for SearchError {
    fn from(e: tantivy::TantivyError) -> Self {
        SearchError::Index(e.to_string())
    }
}

/// Result alias.
pub type Result<T> = std::result::Result<T, SearchError>;

/// Everything searchable about one message.
#[derive(Debug, Clone, Default)]
pub struct DocInput {
    /// Owner.
    pub user_id: String,
    /// Message id.
    pub id: String,
    /// Thread the message belongs to.
    pub thread_id: String,
    /// Account id and address (lower-case): both can be used with `account:`.
    pub account_keys: Vec<String>,
    /// Mailbox roles and lower-cased names the message is in.
    pub boxes: Vec<String>,
    /// Smart Inbox category of the thread.
    pub category: String,
    /// Flag tokens (see [`crate::query::Flag::token`]).
    pub flags: Vec<String>,
    /// Sender names and addresses.
    pub from: String,
    /// Recipient names and addresses (To and Cc).
    pub to: String,
    /// Subject.
    pub subject: String,
    /// Body text.
    pub body: String,
    /// Attachment file names.
    pub attachments: String,
    /// Private note of the conversation.
    pub note: String,
    /// Sent date, unix ms.
    pub date: i64,
}

/// One matching message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Message id.
    pub message_id: String,
    /// Its thread.
    pub thread_id: String,
    /// Sent date, unix ms.
    pub date: i64,
}

/// A page of conversations.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ThreadPage {
    /// Best (newest matching) message per thread, newest first.
    pub hits: Vec<Hit>,
    /// Pass this as `skip` to continue; `None` when nothing is left.
    pub next: Option<usize>,
}

#[derive(Clone, Copy)]
struct Fields {
    user: Field,
    id: Field,
    thread: Field,
    account: Field,
    boxes: Field,
    category: Field,
    flags: Field,
    from: Field,
    to: Field,
    subject: Field,
    body: Field,
    att: Field,
    note: Field,
    date: Field,
}

fn schema() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let text = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer("default")
            .set_index_option(IndexRecordOption::WithFreqsAndPositions),
    );
    // Body text is most of the bytes. Without positions the index stays small enough, at the
    // price that a quoted phrase in the body matches when all its words occur (see text_query).
    let body_opts = TextOptions::default().set_indexing_options(
        TextFieldIndexing::default()
            .set_tokenizer("default")
            .set_index_option(IndexRecordOption::Basic),
    );
    let f = Fields {
        user: b.add_text_field("user", STRING),
        id: b.add_text_field("id", STRING | STORED),
        thread: b.add_text_field("thread", STRING | STORED),
        account: b.add_text_field("account", STRING),
        boxes: b.add_text_field("boxes", STRING),
        category: b.add_text_field("category", STRING),
        flags: b.add_text_field("flags", STRING),
        from: b.add_text_field("from", text.clone()),
        to: b.add_text_field("to", text.clone()),
        subject: b.add_text_field("subject", text.clone()),
        body: b.add_text_field("body", body_opts),
        att: b.add_text_field("att", text.clone()),
        note: b.add_text_field("note", text),
        date: b.add_i64_field("date", INDEXED | FAST | STORED),
    };
    (b.build(), f)
}

/// The search index of one data directory.
pub struct SearchIndex {
    index: Index,
    reader: IndexReader,
    writer: Mutex<IndexWriter>,
    f: Fields,
}

impl SearchIndex {
    /// Opens (or creates) the index in `dir`.
    pub fn open(dir: &Path) -> Result<Arc<Self>> {
        std::fs::create_dir_all(dir).map_err(|e| SearchError::Index(e.to_string()))?;
        let (schema, f) = schema();
        let mmap = tantivy::directory::MmapDirectory::open(dir)
            .map_err(|e| SearchError::Index(e.to_string()))?;
        let index = match Index::open_or_create(mmap, schema.clone()) {
            Ok(index) => index,
            // An index made by an older schema. It is derived data: start empty (with the state
            // file that says what it holds gone too) and let the indexer's catch-up rebuild it.
            // Any other error still surfaces.
            Err(tantivy::TantivyError::SchemaError(why)) => {
                tracing::warn!(reason = %why, "search index has an older schema; rebuilding it");
                std::fs::remove_dir_all(dir).map_err(|e| SearchError::Index(e.to_string()))?;
                std::fs::create_dir_all(dir).map_err(|e| SearchError::Index(e.to_string()))?;
                let mmap = tantivy::directory::MmapDirectory::open(dir)
                    .map_err(|e| SearchError::Index(e.to_string()))?;
                Index::open_or_create(mmap, schema)?
            }
            Err(e) => return Err(e.into()),
        };
        Self::finish(index, f)
    }

    /// An index in memory (tests).
    pub fn in_ram() -> Result<Arc<Self>> {
        let (schema, f) = schema();
        Self::finish(Index::create_in_ram(schema), f)
    }

    fn finish(index: Index, f: Fields) -> Result<Arc<Self>> {
        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()?;
        let writer = index.writer(64_000_000)?;
        Ok(Arc::new(Self {
            index,
            reader,
            writer: Mutex::new(writer),
            f,
        }))
    }

    /// Adds or replaces documents. Call [`SearchIndex::commit`] to make them searchable.
    pub fn upsert(&self, docs: &[DocInput]) -> Result<()> {
        let w = self
            .writer
            .lock()
            .map_err(|_| SearchError::Index("poisoned".into()))?;
        for d in docs {
            w.delete_term(Term::from_field_text(self.f.id, &d.id));
            let mut t = TantivyDocument::default();
            t.add_text(self.f.user, &d.user_id);
            t.add_text(self.f.id, &d.id);
            t.add_text(self.f.thread, &d.thread_id);
            for a in &d.account_keys {
                t.add_text(self.f.account, a);
            }
            for b in &d.boxes {
                t.add_text(self.f.boxes, b);
            }
            t.add_text(self.f.category, &d.category);
            for fl in &d.flags {
                t.add_text(self.f.flags, fl);
            }
            t.add_text(self.f.from, &d.from);
            t.add_text(self.f.to, &d.to);
            t.add_text(self.f.subject, &d.subject);
            t.add_text(self.f.body, &d.body);
            t.add_text(self.f.att, &d.attachments);
            t.add_text(self.f.note, &d.note);
            t.add_i64(self.f.date, d.date);
            w.add_document(t)?;
        }
        Ok(())
    }

    /// Removes documents by message id.
    pub fn delete(&self, ids: &[String]) -> Result<()> {
        let w = self
            .writer
            .lock()
            .map_err(|_| SearchError::Index("poisoned".into()))?;
        for id in ids {
            w.delete_term(Term::from_field_text(self.f.id, id));
        }
        Ok(())
    }

    /// Removes everything (before a rebuild).
    pub fn clear(&self) -> Result<()> {
        let w = self
            .writer
            .lock()
            .map_err(|_| SearchError::Index("poisoned".into()))?;
        w.delete_all_documents()?;
        Ok(())
    }

    /// Makes pending changes durable and searchable.
    pub fn commit(&self) -> Result<()> {
        let mut w = self
            .writer
            .lock()
            .map_err(|_| SearchError::Index("poisoned".into()))?;
        w.commit()?;
        drop(w);
        self.reader.reload()?;
        Ok(())
    }

    /// Merges all segments into one (smaller, faster). Call after a bulk load.
    pub fn optimize(&self) -> Result<()> {
        let mut w = self
            .writer
            .lock()
            .map_err(|_| SearchError::Index("poisoned".into()))?;
        let ids = self.index.searchable_segment_ids()?;
        if ids.len() > 1 {
            let _ = w.merge(&ids).wait();
        }
        w.garbage_collect_files().wait()?;
        drop(w);
        self.reader.reload()?;
        Ok(())
    }

    /// Number of searchable messages.
    pub fn len(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    /// Whether the index holds nothing.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn tokens(&self, text: &str) -> Vec<String> {
        let Some(mut an) = self.index.tokenizers().get("default") else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut ts = an.token_stream(text);
        while ts.advance() {
            out.push(ts.token().text.clone());
        }
        out
    }

    /// Matches `text` in any of `fields`: one token is a term match, several are a phrase.
    fn text_query(&self, text: &str, fields: &[Field]) -> Option<Box<dyn TQuery>> {
        let toks = self.tokens(text);
        if toks.is_empty() {
            return None;
        }
        let per_field: Vec<(Occur, Box<dyn TQuery>)> = fields
            .iter()
            .map(|f| {
                let q: Box<dyn TQuery> = if toks.len() == 1 || *f == self.f.body {
                    // One word, or a body (which stores no positions): every word must occur.
                    if toks.len() > 1 {
                        return (
                            Occur::Should,
                            Box::new(BooleanQuery::new(
                                toks.iter()
                                    .map(|t| {
                                        (
                                            Occur::Must,
                                            Box::new(TermQuery::new(
                                                Term::from_field_text(*f, t),
                                                IndexRecordOption::Basic,
                                            ))
                                                as Box<dyn TQuery>,
                                        )
                                    })
                                    .collect(),
                            )) as Box<dyn TQuery>,
                        );
                    }
                    Box::new(TermQuery::new(
                        Term::from_field_text(*f, &toks[0]),
                        IndexRecordOption::Basic,
                    ))
                } else {
                    Box::new(PhraseQuery::new(
                        toks.iter().map(|t| Term::from_field_text(*f, t)).collect(),
                    ))
                };
                (Occur::Should, q)
            })
            .collect();
        Some(Box::new(BooleanQuery::new(per_field)))
    }

    fn term(&self, field: Field, v: &str) -> Box<dyn TQuery> {
        Box::new(TermQuery::new(
            Term::from_field_text(field, &v.to_lowercase()),
            IndexRecordOption::Basic,
        ))
    }

    fn clause(&self, c: &Clause) -> Option<Box<dyn TQuery>> {
        let f = &self.f;
        match c {
            Clause::Text(t) => {
                self.text_query(t, &[f.subject, f.from, f.to, f.body, f.att, f.note])
            }
            Clause::Note(t) => self.text_query(t, &[f.note]),
            Clause::From(t) => self.text_query(t, &[f.from]),
            Clause::To(t) => self.text_query(t, &[f.to]),
            Clause::Subject(t) => self.text_query(t, &[f.subject]),
            Clause::Is(fl) => Some(self.term(f.flags, fl.token())),
            Clause::In(v) | Clause::Label(v) => Some(self.term(f.boxes, v)),
            Clause::Account(v) => Some(self.term(f.account, v)),
            Clause::Category(v) => Some(self.term(f.category, v)),
            Clause::Before(ts) => Some(Box::new(RangeQuery::new(
                Bound::Unbounded,
                Bound::Excluded(Term::from_field_i64(f.date, *ts)),
            ))),
            Clause::After(ts) => Some(Box::new(RangeQuery::new(
                Bound::Included(Term::from_field_i64(f.date, *ts)),
                Bound::Unbounded,
            ))),
        }
    }

    fn build(&self, user_id: &str, q: &Query) -> Box<dyn TQuery> {
        let mut parts: Vec<(Occur, Box<dyn TQuery>)> = vec![(
            Occur::Must,
            Box::new(TermQuery::new(
                Term::from_field_text(self.f.user, user_id),
                IndexRecordOption::Basic,
            )),
        )];
        let mut positive = false;
        for t in &q.terms {
            // A term that analyses to nothing (only punctuation) asks nothing.
            let Some(tq) = self.clause(&t.clause) else {
                continue;
            };
            if t.negated {
                parts.push((Occur::MustNot, tq));
            } else {
                positive = true;
                parts.push((Occur::Must, tq));
            }
        }
        if !q.names_mailbox() {
            for hidden in ["trash", "spam"] {
                parts.push((Occur::MustNot, self.term(self.f.boxes, hidden)));
            }
        }
        if !positive {
            parts.push((Occur::Must, Box::new(AllQuery)));
        }
        Box::new(BooleanQuery::new(parts))
    }

    /// Runs a query and returns up to `want` conversations, newest match first, after skipping
    /// the first `skip` conversations (the cursor of an earlier page).
    ///
    /// The index holds messages, so conversations are found by walking the matching messages
    /// newest first and keeping the first message of each thread. A deep page therefore costs a
    /// little more than the first; result lists are short, so that is the simple and correct way.
    pub fn search_threads(
        &self,
        user_id: &str,
        q: &Query,
        skip: usize,
        want: usize,
    ) -> Result<ThreadPage> {
        let searcher = self.reader.searcher();
        let query = self.build(user_id, q);
        let need = skip + want + 1;
        let mut seen: HashSet<String> = HashSet::new();
        let mut found: Vec<Hit> = Vec::new();
        let mut offset = 0usize;
        let chunk = (need * 4).clamp(64, 4000);
        loop {
            let top = TopDocs::with_limit(chunk)
                .and_offset(offset)
                .order_by_fast_field::<i64>("date", Order::Desc);
            let docs = searcher.search(&query, &top)?;
            let last_chunk = docs.len() < chunk;
            offset += docs.len();
            for (date, addr) in docs {
                let d: TantivyDocument = searcher.doc(addr)?;
                let get = |f: Field| {
                    d.get_first(f)
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_owned()
                };
                let thread = get(self.f.thread);
                if seen.insert(thread.clone()) {
                    found.push(Hit {
                        message_id: get(self.f.id),
                        thread_id: thread,
                        date: date.unwrap_or_default(),
                    });
                }
            }
            if found.len() >= need || last_chunk {
                break;
            }
        }
        let more = found.len() > skip + want;
        let hits: Vec<Hit> = found.into_iter().skip(skip).take(want).collect();
        let next = more.then_some(skip + hits.len());
        Ok(ThreadPage { hits, next })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_index_with_an_older_schema_is_discarded_and_reopened_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("index");
        {
            // What an older release left behind: another schema and a state file.
            std::fs::create_dir_all(&path).unwrap();
            let mut b = Schema::builder();
            b.add_text_field("id", STRING | STORED);
            let mmap = tantivy::directory::MmapDirectory::open(&path).unwrap();
            Index::open_or_create(mmap, b.build()).unwrap();
            std::fs::write(path.join("mael-state.json"), br#"{"schema":1,"modseq":9}"#).unwrap();
        }
        let index = SearchIndex::open(&path).unwrap();
        assert!(index.is_empty());
        assert!(!path.join("mael-state.json").exists());
        // And it works like a new one.
        drop(index);
        SearchIndex::open(&path).unwrap();
    }
}
